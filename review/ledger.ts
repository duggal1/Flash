import { randomUUID } from 'node:crypto'
import {
  chmodSync,
  closeSync,
  existsSync,
  fsyncSync,
  lstatSync,
  mkdirSync,
  openSync,
  readdirSync,
  renameSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { z } from 'zod'
import { digest, id, key, readSmallFile, revision, type Target } from './contract.js'
import { finding } from './evidence.js'

const keyName = z.string().max(161)
const entry = z.strictObject({
  key: keyName,
  build: id,
  version: z.number().int().positive(),
  operation: z.uuid(),
  fingerprint: z.string().length(64),
  at: z.number(),
  outcome: z.enum(['running', 'verified', 'failed', 'unknown', 'stopped', 'superseded']),
  attempted: z.boolean(),
  rejected: z.boolean().optional(),
  retired: z.boolean().optional(),
  findings: z.array(finding).max(20),
  note: z.string().max(240),
  binding: z.string().length(64).optional(),
  delivery: z.enum(['local', 'sending', 'delivered', 'uncertain']).default('local'),
})
const savedCheck = z.strictObject({ key: keyName, example: z.string().length(64) })
const book = z.strictObject({
  version: z.literal(1),
  entries: z.array(entry).max(400),
  last: z.array(keyName).max(12),
  saved: z.array(savedCheck).max(12),
  failuresOnly: z.boolean(),
  sequence: z.number().int().nonnegative(),
})
export type Entry = z.infer<typeof entry>
type Book = z.infer<typeof book>
const retention = 7 * 24 * 60 * 60 * 1000
const empty = (): Book => ({
  version: 1,
  entries: [],
  last: [],
  saved: [],
  failuresOnly: false,
  sequence: 0,
})

export class Ledger {
  private readonly file: string
  private state: Book

  constructor(root: string, folder: string, project: string) {
    const dir = join(root, 'reviews')
    mkdirSync(dir, { recursive: true, mode: 0o700 })
    chmodSync(dir, 0o700)
    this.file = join(dir, digest([folder, project]) + '.json')
    this.state = empty()
    // Prune inactive projects too, while retaining their saved examples.
    for (const name of readdirSync(dir)) {
      if (!/^[a-f0-9]{64}\.json$/.test(name)) continue
      const file = join(dir, name)
      if (file === this.file) continue
      try {
        const stat = lstatSync(file)
        if (!stat.isFile() || stat.mtimeMs > Date.now() - retention) continue
        const prior = book.parse(JSON.parse(readSmallFile(file, 4 * 1024 * 1024)))
        if (!prior.entries.length || prior.entries.some((e) => e.at >= Date.now() - retention)) continue
        prior.entries = []
        prior.last = []
        this.persist(file, prior)
      } catch {
        // A locked or unreadable project must not keep this one from opening.
      }
    }
    if (existsSync(this.file)) {
      try {
        this.state = book.parse(JSON.parse(readSmallFile(this.file, 4 * 1024 * 1024)))
      } catch {
        throw Error('Review history could not be read. No operation was retried.')
      }
      for (const e of this.state.entries) {
        if (e.outcome === 'running') {
          e.outcome = 'unknown'
          e.note = 'Interrupted before verification.'
        }
        if (e.delivery === 'sending') e.delivery = 'uncertain'
      }
      this.save()
    }
  }

  clear(): void {
    if (this.state.entries.some((e) => e.outcome === 'running' || e.delivery === 'sending'))
      throw Error('Stop running reviews before clearing evidence.')
    if (existsSync(this.file)) unlinkSync(this.file)
    this.state = empty()
  }

  private prune(): void {
    const cutoff = Date.now() - retention
    const newest = new Set<string>()
    const kept: Entry[] = []
    for (const entry of this.state.entries) {
      if (entry.at < cutoff) continue
      if (newest.has(entry.key) && kept.length >= 32) continue
      newest.add(entry.key)
      kept.push(entry)
    }
    this.state.entries = kept
  }

  save(): void {
    this.prune()
    this.persist(this.file, this.state)
  }

  private persist(file: string, state: Book): void {
    const content = JSON.stringify(book.parse(state))
    if (Buffer.byteLength(content) > 4 * 1024 * 1024) throw Error('Review history too large.')
    const part = file + '.' + randomUUID()
    try {
      const fd = openSync(part, 'wx', 0o600)
      try {
        writeFileSync(fd, content)
        fsyncSync(fd)
      } finally {
        closeSync(fd)
      }
      renameSync(part, file)
    } catch (e) {
      if (existsSync(part)) unlinkSync(part)
      throw e
    }
  }

  get data(): Book {
    this.prune()
    return this.state
  }

  latest(name: string): Entry | undefined {
    return this.data.entries.find((row) => row.key === name)
  }

  begin(t: Target, binding?: string, prior?: Entry): Entry {
    const row: Entry = {
      key: key(t),
      build: t.preview.build,
      version: ++this.state.sequence,
      operation: prior?.operation ?? randomUUID(),
      fingerprint: revision(t),
      at: Date.now(),
      outcome: 'running',
      attempted: prior?.attempted ?? false,
      rejected: prior?.rejected,
      findings: [],
      note: '',
      binding: prior ? prior.binding : binding,
      delivery: prior?.delivery ?? 'local',
    }
    this.state.entries.unshift(row)
    return row
  }
}
