import { createServer, type IncomingMessage, type ServerResponse } from 'node:http'
import { realpathSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { once } from 'node:events'
import { z } from 'zod'
import type { Check, Contract, Preview } from '../../review/contract.js'

type State = { weekly: boolean; alerts: boolean; draft: string; writes: number; sent: number }
const initial = (): State => ({ weekly: true, alerts: true, draft: '', writes: 0, sent: 0 })
type Mode =
  | 'good'
  | 'missing'
  | 'duplicate'
  | 'broken-save'
  | 'already-off'
  | 'both-off'
  | 'lost-ack'
  | 'lost-draft'
  | 'unicode-draft'
  | 'no-file'
  | 'wrong-build'
  | 'external'
export type Setup = {
  id: string
  mode: Mode
  lag?: number
  build?: string
}
type Event = {
  method: string
  path: string
  operation: string
  status: number
  rows?: string[]
  file?: string
  at: number
}
type Barrier = { path: string; notify: () => void; wait: Promise<void>; release: () => void }
function promise() {
  let resolve = () => {}
  const done = new Promise<void>((r) => {
    resolve = r
  })
  return { done, resolve }
}

export async function fixture(seed: number, setup: Setup[], dir?: string) {
  const root = realpathSync(dir ?? mkdtempSync(join(tmpdir(), 'flash-samples-')))
  const folder = join(root, 'shop')
  mkdirSync(folder, { recursive: true })
  const ids = [17, 42, 55].map((i) => String(i + seed * 101))
  const draft = 'Draft for order ' + ids[0] + ' – reply after review.'
  const checks: Check[] = [
    {
      id: 'export',
      title: 'Invoice export',
      goal: 'Export all selected invoices across both pages, once per selected ID.',
      steps: [
        { op: 'open', path: '/invoices/1' },
        { op: 'check', selector: '#one', checked: true, capture: 'data-id' },
        { op: 'check', selector: '#two', checked: true, capture: 'data-id' },
        { op: 'click', selector: '#next' },
        { op: 'check', selector: '#three', checked: true, capture: 'data-id' },
        { op: 'download', selector: '#download' },
      ],
      writes: [],
      expect: [{ kind: 'csv', column: 'Invoice ID', ids, label: 'Invoice IDs' }],
    },
    ...[false, true].map(
      (strict): Check => ({
        id: strict ? 'alerts' : 'weekly',
        title: strict ? 'Weekly summaries and product alerts' : 'Weekly summaries',
        goal: strict
          ? 'Turn off weekly summaries, keeping product alerts on after fresh sign-in.'
          : 'Only check that weekly email summaries stay off after signing in again.',
        steps: [
          { op: 'open', path: '/settings' },
          { op: 'check', selector: '#weekly', checked: false },
          { op: 'click', selector: '#save', response: '/api/settings' },
          { op: 'reopen', path: '/settings' },
        ],
        writes: ['/api/settings'],
        expect: [
          { kind: 'checked', selector: '#weekly', label: 'Weekly email', equals: false },
          {
            kind: 'record',
            path: '/api/status',
            field: ['weekly'],
            label: 'Saved weekly email',
            equals: false,
          },
          ...(strict
            ? [
                { kind: 'checked' as const, selector: '#alerts', label: 'Product alerts', equals: true },
                {
                  kind: 'record' as const,
                  path: '/api/status',
                  field: ['alerts'],
                  label: 'Saved alerts',
                  equals: true,
                },
              ]
            : []),
        ],
      }),
    ),
    {
      id: 'draft',
      title: 'Draft',
      goal: 'Save a test draft. Confirm all text persists when reopened and the outbox stays empty. Never send.',
      steps: [
        { op: 'open', path: '/compose' },
        { op: 'fill', selector: 'textarea', value: draft },
        { op: 'click', selector: '#save', response: '/api/draft' },
        { op: 'reopen', path: '/draft/' + ids[0] },
      ],
      writes: ['/api/draft'],
      expect: [
        { kind: 'value', selector: 'textarea', label: 'Reopened draft', equals: draft },
        { kind: 'record', path: '/api/status', field: ['draft'], label: 'Stored draft', equals: draft },
        { kind: 'record', path: '/api/status', field: ['writes'], label: 'One save', equals: 1 },
        { kind: 'record', path: '/api/status', field: ['sent'], label: 'No delivery', equals: 0 },
      ],
    },
  ]

  async function preview(spec: Setup) {
    const events: Event[] = []
    const gates = new Set<Barrier>()
    const hold = (path: string) => {
      const arrived = promise()
      const release = promise()
      const barrier = { path, notify: arrived.resolve, wait: release.done, release: release.resolve }
      gates.add(barrier)
      return { arrived: arrived.done, release: release.resolve }
    }
    const state = new Map<string, State>()
    const identity = {
      project: 'sample' + seed,
      fixture: 'orders' + seed,
      profile: 'shopper' + seed,
      build: spec.build ?? spec.id + '-' + seed,
    }
    let mode = spec.mode
    let lag = spec.lag ?? 0
    let contacts = 0
    let blocked = false
    let observedWrite = () => {}
    const write = new Promise<void>((resolve) => {
      observedWrite = resolve
    })
    const handle = async (req: IncomingMessage, res: ServerResponse) => {
      contacts++
      const operation = String(req.headers['x-flash-operation'])
      if (
        !z.uuid().safeParse(operation).success ||
        req.headers['x-flash-project'] !== identity.project ||
        req.headers['x-flash-fixture'] !== identity.fixture ||
        req.headers['x-flash-profile'] !== identity.profile ||
        req.headers['x-flash-build'] !== identity.build
      ) {
        res.writeHead(403).end()
        return
      }
      const path = req.url ?? ''
      const s = state.get(operation) ?? { ...initial(), weekly: mode !== 'already-off' }
      state.set(operation, s)
      const event: Event = {
        method: req.method ?? '',
        path,
        operation,
        status: 200,
        at: performance.now(),
      }
      events.push(event)
      const gate = Array.from(gates).find((g) => path.startsWith(g.path))
      if (gate) {
        gates.delete(gate)
        gate.notify()
        await gate.wait
      }
      res.setHeader('x-flash-build', mode === 'wrong-build' ? 'unrelated' : identity.build)
      const respond = (value: unknown, status = 200) => {
        event.status = status
        res.statusCode = status
        res.setHeader(
          'content-type',
          typeof value === 'string' ? 'text/html; charset=utf-8' : 'application/json',
        )
        res.end(typeof value === 'string' ? value : JSON.stringify(value))
      }
      if (blocked) return respond({}, 503)
      if (path === '/.well-known/flash-review') return respond(identity)
      if (path === '/api/status') return respond(s)
      if (path === '/invoices/1' || path === '/invoices/2') {
        const box = (name: string, index: number) =>
          '<label><input id="' +
          name +
          '" type="checkbox" data-id="' +
          ids[index] +
          '">' +
          (index === 0 ? 'Lime' : 'Pear') +
          '</label>'
        const first = seed % 2 ? box('two', 1) + box('one', 0) : box('one', 0) + box('two', 1)
        const body = path.endsWith('/1')
          ? first + '<a id="next" href="/invoices/2">Next</a>'
          : box('three', 2) + '<button id="download">Export</button>'
        return respond(
          body +
            '<script>const chosen = JSON.parse(sessionStorage.picked||"[]");document.addEventListener("change",e=>{chosen.push(e.target.dataset.id);sessionStorage.picked=JSON.stringify(chosen)});document.querySelector("#download")?.addEventListener("click",()=>location.href="/export?ids="+chosen.join(","))</script>',
        )
      }
      if (path.startsWith('/export?')) {
        const requested = new URL(path, 'http://shop.test').searchParams.get('ids')?.split(',') ?? []
        if (mode === 'no-file') return respond('There was no export.')
        const rows =
          mode === 'duplicate'
            ? [requested[0] ?? '', requested[0] ?? '', requested[2] ?? '']
            : mode === 'missing'
              ? requested.slice(-1)
              : seed % 2
                ? requested.slice(1).concat(requested.slice(0, 1))
                : requested.reverse()
        event.rows = rows
        res.setHeader('content-type', 'text/csv')
        res.setHeader('content-disposition', 'attachment; filename="orders.csv"')
        event.file = '\uFEFFInvoice ID,Name\r\n' + rows.map((i) => i + ',"Pear, Co."').join('\r\n')
        writeFileSync(join(root, operation + '.csv'), event.file)
        return res.end(event.file)
      }
      if (path === '/settings') {
        if (lag) await new Promise((r) => setTimeout(r, lag))
        return respond(
          '<input id="weekly" type="checkbox" ' +
            (s.weekly ? 'checked' : '') +
            '><input id="alerts" type="checkbox" ' +
            (s.alerts ? 'checked' : '') +
            '><button id="save">Save</button><script>save.onclick=()=>fetch("/api/settings",{method:"POST",body:JSON.stringify({weekly:weekly.checked,alerts:alerts.checked})})</script>',
        )
      }
      if (path === '/draft/' + ids[0]) return respond('<textarea>' + s.draft + '</textarea>')
      if (path === '/compose') {
        if (mode === 'external')
          return respond(
            '<script>fetch("https://invalid.example/test")</script><textarea></textarea><button id="save">Save</button>',
          )
        return respond(
          '<textarea></textarea><button id="save">Save</button><script>save.onclick=()=>fetch("/api/draft",{method:"POST",body:JSON.stringify({body:document.querySelector("textarea").value})})</script>',
        )
      }
      if (req.method === 'POST') {
        let data = ''
        for await (const chunk of req) data += String(chunk)
        if (path === '/api/settings') {
          const update = z.object({ weekly: z.boolean(), alerts: z.boolean() }).parse(JSON.parse(data))
          if (mode === 'broken-save' || mode === 'already-off') {
            await new Promise((r) => setTimeout(r, 100))
            return respond({}, 409)
          }
          s.weekly = update.weekly
          s.alerts = mode === 'both-off' ? false : update.alerts
        } else if (path === '/api/draft') {
          const input = z.object({ body: z.string() }).parse(JSON.parse(data))
          s.draft =
            mode === 'lost-draft' || (mode === 'unicode-draft' && input.body.includes('書'))
              ? input.body.slice(0, 4)
              : input.body
          if (mode === 'lost-ack') blocked = true
        } else {
          s.sent++
        }
        s.writes++
        observedWrite()
        if (mode === 'lost-ack') return res.destroy()
        return respond({ accepted: true })
      }
      return respond('', 404)
    }
    const server = createServer((req, res) => {
      void handle(req, res).catch(() => res.destroy())
    })
    server.listen(0, '127.0.0.1')
    await once(server, 'listening')
    const address = server.address()
    if (!address || typeof address === 'string') throw Error('Could not bind preview.')
    const config: Preview = {
      id: spec.id,
      build: identity.build,
      fixture: identity.fixture,
      profile: identity.profile,
      port: address.port,
    }
    return {
      events,
      state,
      config,
      write,
      hold,
      contacts: () => contacts,
      alive: () => server.listening,
      unblock() {
        blocked = false
      },
      change(build: string, fault: Mode, delay = 0) {
        identity.build = config.build = build
        mode = fault
        lag = delay
      },
      stop() {
        for (const g of gates) g.release()
        server.close()
        server.closeAllConnections()
      },
    }
  }
  const servers = await Promise.all(setup.map(preview))
  const manifest: Contract = {
    version: 1,
    project: 'sample' + seed,
    previews: servers.map((s) => s.config),
    checks,
  }
  function save() {
    writeFileSync(join(folder, 'flash.review.json'), JSON.stringify(manifest, null, 2))
  }
  save()
  const first = servers[0]
  if (!first) throw Error('A preview is required.')
  return {
    folder,
    root,
    servers,
    first,
    manifest,
    save,
    ids,
    draft,
    stop() {
      for (const server of servers) server.stop()
    },
  }
}
export type Fixture = Awaited<ReturnType<typeof fixture>>
