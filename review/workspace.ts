import { z } from 'zod'
import { binding, deliver } from './channel.js'
import { verifyIdentity } from './preview.js'
import { BrowserPool } from './browser.js'
import { Interruptions } from './interruptions.js'
import { Slots } from './slots.js'
import { digest, key, load, Missing, revision, targets, type Target } from './contract.js'
import { Ledger, type Entry } from './ledger.js'
import { delivery, details, sentence } from './report.js'
import { decision, selectChecks, saveChecks, type Decision } from './decision.js'

type Job = { task: number; row: Entry; abort: AbortController }
type Event = (task: number, kind: string, value: unknown) => void
type Pair = { target: Target; row: Entry }

export class Workspace {
  private ledger: Ledger
  private project: string
  private active = new Map<string, Job>()
  private revision = ''
  private catalog = new Map<string, Target>()
  private browser = new BrowserPool()
  private deliveries = new Map<number, AbortController>()
  private slots = new Slots(3)
  readonly interruptions = new Interruptions()
  private closed = false

  constructor(
    root: string,
    private readonly folder: string,
    private readonly emit: Event,
  ) {
    const manifest = load(folder)
    this.project = manifest.project
    this.ledger = new Ledger(root, folder, this.project)
    this.refresh()
  }

  async ready(): Promise<void> {
    await this.browser.prepare()
  }

  private refresh(): void {
    if (this.closed) throw Error('Review is closed.')
    const manifest = load(this.folder)
    if (manifest.project !== this.project) throw Error('The project changed. Open review again.')
    const hash = digest(manifest)
    if (this.revision === hash) return
    this.revision = hash
    this.catalog = new Map(targets(manifest).map((t) => [key(t), t]))
    let changed = false
    const current = new Map(Array.from(this.catalog, ([name, t]) => [name, revision(t)]))
    for (const entry of this.ledger.data.entries) {
      if (entry.fingerprint !== current.get(entry.key) && entry.outcome !== 'superseded') {
        if (this.active.get(entry.key)?.row === entry) this.abort(entry.key)
        entry.outcome = 'superseded'
        changed = true
      }
    }
    if (changed) this.ledger.save()
  }

  private need(name: string): Target {
    const t = this.catalog.get(name)
    if (!t) throw Error('Unknown project check. Nothing was sent.')
    return t
  }

  private abort(name: string): void {
    const job = this.active.get(name)
    if (!job) return
    this.active.delete(name)
    job.row.outcome = job.row.attempted ? 'unknown' : 'stopped'
    if (job.row.attempted)
      job.row.note = 'Stopped after dispatch. Read back the saved state before retrying.'
    job.abort.abort()
  }

  cancel(task?: number): void {
    let dirty = false
    for (const [name, job] of this.active)
      if (task === undefined || task === job.task) {
        this.abort(name)
        dirty = true
      }
    for (const [id, controller] of this.deliveries)
      if (task === undefined || task === id) controller.abort()
    if (!this.closed && dirty) this.ledger.save()
  }

  async close(): Promise<void> {
    if (this.closed) return
    try {
      this.cancel()
    } finally {
      this.closed = true
      await this.browser.close()
    }
  }

  clear(): void {
    if (this.active.size || this.deliveries.size) throw Error('Stop the review first.')
    this.ledger.clear()
  }

  snapshot() {
    this.refresh()
    return {
      project: this.project,
      saved: this.ledger.data.saved.map((s) => s.key),
      checks: Array.from(this.catalog.values(), (t) => details(t, this.ledger.latest(key(t)))),
    }
  }

  context() {
    const state = this.snapshot()
    const { last, saved, failuresOnly } = this.ledger.data
    const context = {
      project: state.project,
      available: state.checks.map((c) => {
        const check = this.need(c.key).check
        const evidence = check.expect.map((o) => [o.label, o.kind])
        return [c.key, c.goal, c.build, c.outcome, evidence]
      }),
      last: last.filter((k) => this.catalog.has(k)),
      saved: saved.map((s) => s.key),
      failuresOnly,
    }
    if (Buffer.byteLength(JSON.stringify(context)) > 32768)
      throw Error(
        'This check list is too large. Shorten the descriptions or reduce the number of previews.',
      )
    return context
  }

  private async runOne(
    task: number,
    t: Target,
    recover: boolean,
    old?: Entry,
  ): Promise<Pair | undefined> {
    const name = key(t)
    const row = this.ledger.begin(t, binding(this.folder, t), recover ? old : undefined)
    const abort = new AbortController()
    this.active.set(name, { task, row, abort })
    const current = () => this.active.get(name)?.row === row
    const began = performance.now()
    const dispatched = new Set<string>()
    const guard = () => {
      abort.signal.throwIfAborted()
      this.refresh()
      if (!current() || (this.need(name) !== t && digest(this.need(name)) !== digest(t)))
        throw new Missing('Preview changed during the check.')
    }
    const beforeWrite = (path: string) => {
      guard()
      if (recover || dispatched.has(path)) throw new Missing('Blocked a repeated or unexpected write.')
      row.attempted = true
      this.ledger.save()
      dispatched.add(path)
      this.emit(task, 'write', { version: row.version })
    }
    try {
      this.ledger.save()
      const results = await this.slots.use(async () => {
        guard()
        const signal = AbortSignal.any([abort.signal, AbortSignal.timeout(20000)])
        const found = await this.browser.check(
          {
            target: t,
            operation: row.operation,
            signal,
            beforeWrite,
            rejectedWrite: () => {
              guard()
              row.rejected = true
              this.ledger.save()
            },
            interruptions: this.interruptions,
          },
          recover,
        )
        signal.throwIfAborted()
        return found
      })
      guard()
      // A mismatch proves failure. Already matching data alone cannot prove
      // a save that the service refused, even after a restart and readback.
      if (row.rejected && results.every((item) => item.matched))
        throw new Missing('The preview rejected a save. Matching data cannot confirm the write.')
      row.findings = results
      row.outcome = results.every((f) => f.matched) ? 'verified' : 'failed'
    } catch (error) {
      if (!current()) return
      row.outcome = 'unknown'
      row.note =
        error instanceof Missing ? error.message : 'I could not confirm the result from this preview.'
    } finally {
      if (current()) this.active.delete(name)
    }
    row.at = Date.now()
    this.ledger.save()
    this.emit(task, 'observed', {
      key: name,
      outcome: row.outcome,
      version: row.version,
      ms: Math.round(performance.now() - began),
    })
    return { target: t, row }
  }

  private summarize(rows: Pair[], failuresOnly: boolean) {
    const relevant = rows.filter((p) => !failuresOnly || p.row.outcome !== 'verified')
    return {
      text: relevant.length
        ? relevant.map(({ target, row }) => sentence(target, row)).join(' ')
        : rows.length
          ? 'No failures in the checks that finished.'
          : 'No results yet.',
      complete: rows.length > 0 && rows.every((p) => ['failed', 'verified'].includes(p.row.outcome)),
      rows: rows.map(({ target, row }) => details(target, row)),
    }
  }

  prepare() {
    const context = this.context()
    const failed: Record<string, number> = {}
    for (const name of this.catalog.keys()) {
      const row = this.ledger.latest(name)
      if (row?.outcome === 'failed') failed[name] = row.version
    }
    return { context, seen: { revision: this.revision, failed } }
  }

  apply(task: number, packet: unknown) {
    const { plan, seen } = z
      .strictObject({
        plan: z.unknown(),
        seen: z.strictObject({
          revision: z.string().length(64),
          failed: z.record(z.string(), z.number().int()),
        }),
      })
      .parse(packet)
    return this.execute(task, plan, seen)
  }

  report(input: unknown) {
    this.refresh()
    const versions = z
      .array(z.strictObject({ key: z.string(), version: z.number().int() }))
      .max(12)
      .parse(input)
    const rows: Pair[] = []
    for (const ref of versions) {
      const entry = this.ledger.latest(ref.key)
      if (
        !entry ||
        entry.version !== ref.version ||
        entry.outcome === 'superseded' ||
        entry.outcome === 'stopped'
      )
        continue
      rows.push({ target: this.need(ref.key), row: entry })
    }
    return rows.length
      ? this.summarize(rows, this.ledger.data.failuresOnly)
      : { text: '', complete: false, stopped: true }
  }

  private reporting(d: Decision) {
    if (d.failuresOnly !== undefined && this.ledger.data.failuresOnly !== d.failuresOnly) {
      this.ledger.data.failuresOnly = d.failuresOnly
      this.ledger.save()
    }
  }

  async execute(
    task: number,
    input: unknown,
    seen?: { revision: string; failed: Record<string, number> },
  ) {
    this.refresh()
    const d = decision.parse(input)
    if (seen && this.revision !== seen.revision && !['stop', 'leave', 'status'].includes(d.op))
      throw Error('The project changed while planning. No new action was taken.')
    const state = this.ledger.data
    if (d.op === 'unsupported') throw Error('That request is outside the available review checks.')
    if (d.op === 'leave') return { leave: true, text: 'Review closed.', complete: true }
    const { selection, selected } = selectChecks(d, this.ledger, this.catalog, (name) => this.need(name))
    const existing: Pair[] = selected.flatMap((target) => {
      const row = this.ledger.latest(key(target))
      return row ? [{ target, row }] : []
    })
    if (d.op === 'status') {
      if (existing.length !== selected.length) throw Error('One or more checks have not run.')
      this.reporting(d)
      return {
        ...this.summarize(existing, d.failuresOnly ?? state.failuresOnly),
        reveal: d.checks.length === 1 ? d.checks[0] : undefined,
      }
    }
    if (d.op === 'save') {
      saveChecks(this.ledger, selected, !!d.append)
      this.ledger.save()
      return { text: 'Saved ' + state.saved.length + ' checks for this project.', complete: true }
    }
    if (d.op === 'stop') {
      const running = selection.filter((name) => this.active.has(name))
      for (const name of running) this.abort(name)
      if (running.length) this.emit(task, 'barrier', { count: running.length })
      this.ledger.save()
      return {
        text: running.length
          ? 'Stopped ' + running.map((n) => this.need(n).check.title).join(', ') + '.'
          : 'No matching check is running.',
        complete: !!running.length,
      }
    }
    if (d.op === 'deliver') {
      const [item] = existing
      if (selection.length !== 1 || !item || item.row.outcome !== 'failed')
        throw Error('No current failed check to deliver.')
      if (seen && seen.failed[item.row.key] !== item.row.version)
        throw Error('The finding changed before delivery. It is still local.')
      const abort = new AbortController()
      this.deliveries.set(task, abort)
      try {
        if (item.row.binding && item.row.delivery === 'local') {
          try {
            await verifyIdentity({
              target: item.target,
              operation: item.row.operation,
              signal: AbortSignal.any([abort.signal, AbortSignal.timeout(5000)]),
              interruptions: this.interruptions,
              beforeWrite: () => {
                throw Error('Read-only')
              },
            })
          } catch {
            throw Error('Cannot confirm the build. I kept the finding locally.')
          }
        }
        await deliver(
          this.folder,
          item.target,
          item.row,
          abort.signal,
          () => this.ledger.save(),
          () => {
            this.refresh()
            return (
              !this.interruptions.pending &&
              this.ledger.latest(item.row.key) === item.row &&
              item.row.outcome === 'failed' &&
              digest(this.need(item.row.key)) === digest(item.target)
            )
          },
        )
      } finally {
        this.deliveries.delete(task)
        if (!this.closed) this.ledger.save()
      }
      return {
        reveal: item.row.key,
        text: delivery(item.target, item.row),
        complete: item.row.delivery === 'delivered',
        rows: [details(item.target, item.row)],
      }
    }
    const due = selected.filter((t) => {
      const row = this.ledger.latest(key(t))
      return d.op !== 'changed' || (row?.outcome === 'superseded' && !row.retired)
    })
    if (d.op === 'changed' && !due.length) {
      this.reporting(d)
      return { text: 'No checked build or example changed.', complete: true }
    }
    const jobs = due.map((t) => {
      const old = this.ledger.latest(key(t))
      if (
        d.op === 'recover' &&
        (old?.outcome !== 'unknown' || !old.attempted || old.fingerprint !== revision(t))
      )
        throw Error('No interrupted operation matches this build.')
      if (d.op !== 'recover' && old?.outcome === 'unknown' && old.attempted)
        throw Error('The previous write is unconfirmed. Check its saved state first.')
      if (this.active.has(key(t)) && !d.replace.includes(key(t)))
        throw Error('A selected check is already running.')
      return { t, old }
    })
    if (d.failuresOnly !== undefined) state.failuresOnly = d.failuresOnly
    if (d.save) saveChecks(this.ledger, selected, d.save === 'append')
    for (const name of d.replace) {
      this.abort(name)
      const old = this.ledger.latest(name)
      if (old) {
        old.outcome = 'superseded'
        old.retired = true
      }
    }
    if (d.op !== 'changed' && d.op !== 'recover') {
      const kept = d.replace.length
        ? state.last.filter(
            (k) => this.catalog.has(k) && !d.replace.includes(k) && !selection.includes(k),
          )
        : []
      state.last = kept.length + selection.length <= 12 ? kept.concat(selection) : selection
    }
    this.ledger.save()
    this.emit(task, 'started', {
      checks: due.map(key),
      text: 'Checking ' + due.map((t) => t.check.title).join(', ') + '.',
    })
    const results = await Promise.all(
      jobs.map((job) => this.runOne(task, job.t, d.op === 'recover', job.old)),
    )
    if (this.closed) return { text: '', complete: false, stopped: true }
    this.refresh()
    const current = results.filter(
      (p): p is Pair =>
        !!p && this.ledger.latest(key(p.target)) === p.row && p.row.outcome !== 'superseded',
    )
    if (!current.length) return { text: '', complete: false, stopped: true }
    const summary = this.summarize(current, this.ledger.data.failuresOnly)
    return { ...summary, text: summary.text + (d.save ? ' Saved the checks.' : ''), checked: true }
  }
}
