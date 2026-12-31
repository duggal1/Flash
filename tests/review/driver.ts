import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process'
import { constants, cpSync, existsSync, realpathSync } from 'node:fs'
import { EventEmitter, once } from 'node:events'
import { resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { z } from 'zod'
import { Workspace } from '../../review/workspace.js'
import type { Fixture } from './fixture.js'

export const row = z.object({
  key: z.string(),
  outcome: z.string(),
  version: z.number().optional(),
  build: z.string(),
  evidence: z.array(z.object({ label: z.string(), detail: z.string(), matched: z.boolean() })),
  delivery: z.string().optional(),
})
export const response = z.object({
  complete: z.boolean(),
  text: z.string(),
  rows: z.array(row).default([]),
  stopped: z.boolean().optional(),
})
export type Response = z.infer<typeof response>
export type Timings = {
  request: string
  elapsed?: number
  first?: number
  plan?: number
  observed?: number
  barrier?: number
  lastWrite?: number
  start?: number
  spoken?: string
  transcript?: string
  endpoint?: number
  pcm?: number
  verdict?: number
  input?: number
  cached?: number
  output?: number
  model?: string
  effort?: string
  tier?: string
  warm?: boolean
  decision?: unknown
  answer?: string
  said?: string
  error?: string
}
export type Input = { op: string; checks?: string[]; replace?: string[]; failuresOnly?: boolean }
export interface Driver {
  ask(request: string, control: Input): Promise<Response>
  snapshot(): Promise<z.infer<typeof row>[]>
  close(): Promise<void>
}
export type Measure = { turns: Timings[]; startup: number[]; forbidden: number; model: string }
export const measure = (): Measure => ({ turns: [], startup: [], forbidden: 0, model: '' })

export class Local implements Driver {
  private n = 0
  private workspace: Workspace
  constructor(
    f: Fixture,
    private readonly recorded?: (request: string) => unknown,
  ) {
    this.workspace = new Workspace(f.root, f.folder, () => {})
  }
  async ask(request: string, control: Input) {
    const { seen } = this.workspace.prepare()
    const plan = this.recorded ? this.recorded(request) : control
    return response.parse(await this.workspace.apply(++this.n, { plan, seen }))
  }
  async snapshot() {
    return this.workspace.snapshot().checks
  }
  async close() {
    await this.workspace.close()
  }
}

const message = z.object({
  ms: z.number(),
  id: z.number().optional(),
  kind: z.string(),
  n: z.number().nullable().optional(),
  value: z.unknown().optional(),
  model: z.string().optional(),
})
type Message = z.infer<typeof message>
export type Mode = 'warm' | 'cold'
export class Live implements Driver {
  private messages: Message[] = []
  private events = new EventEmitter()
  private child: ChildProcessWithoutNullStreams
  private exited = false
  private n = 0
  private failure = ''
  private began = performance.now()
  private constructor(
    f: Fixture,
    mode: Mode,
    private readonly stats: Measure,
  ) {
    const binary = realpathSync(process.env.FLASH_TEST_DRIVER ?? 'engine/target/release/examples/review')
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      FLASH_SHELL: process.env.FLASH_SHELL ?? resolve('tests/cases/shell'),
      FLASH_REX: '/usr/bin/false',
    }
    delete env.FLASH_TRACE
    if (env.FLASH_REVIEW_SPEECH) {
      if (!env.FLASH_MODELS) throw Error('Set FLASH_MODELS to the isolated local models.')
      for (const role of ['listen', 'speak']) {
        const destination = resolve(f.root, role)
        if (!existsSync(destination))
          cpSync(resolve(env.FLASH_MODELS, role), destination, {
            recursive: true,
            mode: constants.COPYFILE_FICLONE_FORCE,
          })
      }
    }
    this.child = spawn(binary, [f.folder, f.root, mode], { env })
    const stop = () => {
      this.exited = true
      this.events.emit('update')
    }
    this.child.once('close', stop)
    this.child.once('error', (e) => {
      this.failure = e.message
      stop()
    })
    this.child.stderr.setEncoding('utf8').on('data', (v: string) => {
      this.failure = (this.failure + v).slice(-300)
    })
    createInterface({ input: this.child.stdout }).on('line', (text) => {
      const m = message.parse(JSON.parse(text))
      if (m.kind === 'forbidden') stats.forbidden++
      this.messages.push(m)
      this.events.emit('update')
    })
  }
  static async start(f: Fixture, mode: Mode, stats: Measure) {
    const d = new Live(f, mode, stats)
    try {
      const ready = await d.next(0, (e) => e.kind === 'ready')
      stats.startup.push(Math.round(performance.now() - d.began))
      stats.model = ready.model ?? ''
      if (stats.model !== (process.env.FLASH_PLANNER ?? 'gpt-6.1-terra')) throw Error('Unexpected model')
      return d
    } catch (e) {
      await d.close()
      throw e
    }
  }
  private async next(from: number, match: (m: Message) => boolean, timeout = 95_000) {
    const signal = AbortSignal.timeout(timeout)
    for (;;) {
      const found = this.messages.slice(from).find(match)
      if (found) return found
      if (this.exited) throw Error('Driver closed. ' + this.failure)
      await once(this.events, 'update', { signal })
    }
  }
  private send(op: string, request?: string) {
    if (this.exited) throw Error('Driver closed. ' + this.failure)
    const n = ++this.n
    this.child.stdin.write(JSON.stringify({ n, op, request }) + '\n')
    return n
  }
  async ask(request: string): Promise<Response> {
    const time: Timings = { request }
    this.stats.turns.push(time)
    const from = this.messages.length
    const start = performance.now()
    this.send('request', request)
    try {
      const begin = await this.next(
        from,
        (e) => e.kind === 'begin' || e.kind === 'missed',
        process.env.FLASH_REVIEW_SPEECH ? 25_000 : 95_000,
      )
      if (begin.kind === 'missed') throw Error('Incomplete speech input')
      const end = await this.next(from, (e) => e.id === begin.id && ['end', 'error'].includes(e.kind))
      const all = this.messages.slice(from).filter((e) => e.id === begin.id)
      time.elapsed = Math.round(performance.now() - start)
      let boot = time.elapsed - (end.ms - begin.ms)
      if (process.env.FLASH_REVIEW_SPEECH) {
        const fixture = z
          .object({ end: z.number() })
          .parse(this.messages.slice(from).find((m) => m.kind === 'input')?.value)
        time.transcript = z.object({ goal: z.string() }).parse(begin.value).goal
        time.spoken = process.env.FLASH_REVIEW_SPEECH
        time.endpoint = boot = begin.ms - fixture.end
        time.elapsed = end.ms - fixture.end
        if (end.kind === 'end' && end.value !== 'Stopped') {
          const output = await this.next(
            from,
            (m) =>
              m.id === begin.id &&
              m.kind === 'timing' &&
              z.object({ first_pcm_ms: z.number(), progress: z.literal(false) }).safeParse(m.value)
                .success,
            12_000,
          )
          time.verdict = output.ms - fixture.end
          if (time.endpoint < 0) throw Error('Command began before the speech fixture ended')
          const audio = this.messages
            .slice(from)
            .find(
              (m) =>
                m.id === begin.id &&
                m.kind === 'timing' &&
                z.object({ first_pcm_ms: z.number() }).safeParse(m.value).success,
            )
          if (audio) time.pcm = audio.ms - fixture.end
        }
      }
      for (const m of all) {
        if (m.kind === 'review_plan') time.decision = m.value
        if (m.kind === 'timing') {
          const metrics = z
            .object({
              warm: z.boolean(),
              first_ms: z.number().nullable(),
              reply_ms: z.number(),
              resolved: z.object({ model: z.string(), effort: z.string(), tier: z.string() }).nullish(),
              usage: z
                .object({
                  inputTokens: z.number().optional(),
                  outputTokens: z.number().optional(),
                  cachedInputTokens: z.number().optional(),
                })
                .nullish(),
            })
            .safeParse(m.value)
          if (metrics.success) {
            const { usage, resolved } = metrics.data
            time.input = usage?.inputTokens
            time.cached = usage?.cachedInputTokens
            time.output = usage?.outputTokens
            time.model = resolved?.model
            time.effort = resolved?.effort
            time.tier = resolved?.tier
            time.warm = metrics.data.warm
            if (metrics.data.first_ms !== null) time.first = metrics.data.first_ms + boot
            time.plan = metrics.data.reply_ms + boot
          }
        }
        if (m.kind === 'status') time.start = m.ms - begin.ms + boot
        if (m.kind === 'review_write') time.lastWrite = m.ms - begin.ms + boot
        if (m.kind === 'review_barrier') time.barrier = m.ms - begin.ms + boot
        if (m.kind === 'review_observed') time.observed ??= m.ms - begin.ms + boot
        if (m.kind === 'delta') time.said = String(m.value)
      }
      if (end.kind === 'error') throw Error(String(end.value))
      if (end.value === 'Stopped') return { stopped: true, text: '', complete: false, rows: [] }
      const result = response.parse(all.find((e) => e.kind === 'review_result')?.value)
      time.answer = result.text
      if (time.said && time.said !== time.answer) throw Error('Announcement did not match result')
      return result
    } catch (e) {
      time.error = String(e)
      time.elapsed ??= Math.round(performance.now() - start)
      throw e
    }
  }
  async snapshot() {
    const start = this.messages.length
    const n = this.send('snapshot')
    const m = await this.next(start, (e) => e.kind === 'accepted' && e.n === n)
    return z.object({ checks: z.array(row) }).parse(m.value).checks
  }
  async close() {
    if (this.exited) return
    this.child.stdin.end(JSON.stringify({ op: 'quit' }) + '\n')
    const stop = setTimeout(() => this.child.kill(), 6000)
    try {
      await once(this.child, 'close')
    } finally {
      clearTimeout(stop)
    }
  }
}
