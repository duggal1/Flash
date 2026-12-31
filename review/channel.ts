import { createHmac, randomBytes, randomUUID } from 'node:crypto'
import { chmodSync, linkSync, lstatSync, mkdirSync, unlinkSync, writeFileSync } from 'node:fs'
import { connect, createServer, type Socket } from 'node:net'
import { z } from 'zod'
import { digest, key, readSmallFile, revision, type Target } from './contract.js'
import { totals } from './evidence.js'
import type { Entry } from './ledger.js'

const grant = z.strictObject({
  id: z.uuid(),
  session: z.string().length(64),
  turn: z.string().length(64),
  target: z.string().length(64),
  secret: z.string().length(64),
  expires: z.number(),
  pid: z.number().int().positive(),
})
type Grant = z.infer<typeof grant>
const packet = z.strictObject({
  id: z.uuid(),
  version: z.number().int().positive(),
  gaps: z.array(z.number().int().min(1).max(20)).min(1).max(20),
  counts: totals.optional(),
})
type Packet = z.infer<typeof packet>

function address(folder: string, t: Target): string {
  const user = process.getuid?.()
  if (user === undefined) throw Error('A local user is required.')
  const dir = '/tmp/flash-review-' + user
  mkdirSync(dir, { mode: 0o700, recursive: true })
  const st = lstatSync(dir)
  if (!st.isDirectory() || st.uid !== user || st.mode & 0o077) throw Error('Invalid review channel.')
  return dir + '/' + digest([folder, t.project, key(t)]).slice(0, 36)
}

function signature(g: Grant, value: unknown): string {
  return createHmac('sha256', g.secret)
    .update(JSON.stringify([g.id, g.target, g.session, g.turn, value]))
    .digest('hex')
}

function readGrant(path: string): Grant | undefined {
  try {
    return grant.parse(JSON.parse(readSmallFile(path + '.grant', 2048)))
  } catch {
    return
  }
}

function live(path: string): Grant | undefined {
  try {
    const g = readGrant(path)
    if (!g || g.expires <= Date.now()) return
    process.kill(g.pid, 0)
    return g
  } catch {
    return
  }
}

function lookup(folder: string, t: Target): Grant | undefined {
  const g = live(address(folder, t))
  return g && g.target === digest(t) ? g : undefined
}

export function binding(folder: string, t: Target): string | undefined {
  const g = lookup(folder, t)
  return g ? digest(g) : undefined
}

function listen(socket: Socket, receive: (v: unknown) => void): void {
  let body = ''
  socket.setTimeout(2000, () => socket.destroy())
  socket.setEncoding('utf8')
  socket.on('error', () => socket.destroy())
  socket.on('data', (chunk: string) => {
    body += chunk
    if (body.length > 4096) return socket.destroy()
    if (!body.includes('\n')) return
    socket.removeAllListeners('data')
    try {
      receive(JSON.parse(body))
    } catch {
      socket.destroy()
    }
  })
}

export function receive(
  folder: string,
  t: Target,
  session: string,
  turn: string,
  accept: (value: Packet) => void,
  ready: () => void,
  signal?: AbortSignal,
): Promise<void> {
  if (!session.trim() || !turn.trim()) throw Error('Both session and turn identity are required.')
  signal?.throwIfAborted()
  const path = address(folder, t)
  const g: Grant = {
    id: randomUUID(),
    session: digest(session),
    turn: digest(turn),
    target: digest(t),
    pid: process.pid,
    expires: Date.now() + 15 * 60_000,
    secret: randomBytes(32).toString('hex'),
  }
  const socketName = path + '-' + g.id.slice(0, 12)
  if (live(path)) throw Error('A session is already waiting for this check.')
  const stale = readGrant(path)
  if (stale && !live(path) && readGrant(path)?.id === stale.id) {
    unlinkSync(path + '.grant')
    try {
      unlinkSync(path + '-' + stale.id.slice(0, 12))
    } catch {}
  }
  return new Promise((resolve, reject) => {
    let consumed = false
    let finished = false
    const cancel = () => finish()
    const finish = (e?: Error) => {
      if (finished) return
      finished = true
      signal?.removeEventListener('abort', cancel)
      clearTimeout(timer)
      server.close()
      if (readGrant(path)?.id === g.id) {
        try {
          unlinkSync(path + '.grant')
        } catch {}
      }
      if (e) reject(e)
      else resolve()
    }
    const timer = setTimeout(() => finish(Error('Feedback channel expired.')), g.expires - Date.now())
    const server = createServer((socket) => {
      listen(socket, (raw) => {
        const msg = z.strictObject({ packet, mac: z.string() }).parse(raw)
        if (
          finished ||
          consumed ||
          lookup(folder, t)?.id !== g.id ||
          signature(g, msg.packet) !== msg.mac
        )
          return socket.destroy()
        consumed = true
        try {
          accept(msg.packet)
          socket.end(JSON.stringify(signature(g, ['accepted', msg.packet.id])) + '\n')
          finish()
        } catch {
          socket.destroy()
          finish(Error('The receiver could not accept the finding.'))
        }
      })
    })
    signal?.addEventListener('abort', cancel, { once: true })
    server.once('error', finish)
    server.listen(socketName, () => {
      try {
        chmodSync(socketName, 0o600)
        if (finished) return server.close()
        const temp = socketName + '.grant'
        writeFileSync(temp, JSON.stringify(g), { flag: 'wx', mode: 0o600 })
        try {
          linkSync(temp, path + '.grant')
        } finally {
          unlinkSync(temp)
        }
        ready()
      } catch {
        finish(Error('Cannot bind the feedback channel.'))
      }
    })
  })
}

export async function deliver(
  folder: string,
  t: Target,
  e: Entry,
  signal: AbortSignal,
  persist: () => void,
  current: () => boolean,
): Promise<void> {
  if (signal.aborted || e.outcome !== 'failed' || e.delivery !== 'local' || !e.binding) return
  const g = lookup(folder, t)
  if (!g || digest(g) !== e.binding || e.fingerprint !== revision(t)) return
  const value = packet.parse({
    id: e.operation,
    version: e.version,
    counts: e.findings.find((f) => !f.matched && f.counts)?.counts,
    gaps: e.findings.flatMap((f, i) => (f.matched ? [] : [i + 1])),
  })
  if (!value.gaps.length) return
  await new Promise<void>((resolve) => {
    const socket = connect(address(folder, t) + '-' + g.id.slice(0, 12))
    const abort = () => {
      socket.destroy()
    }
    signal.addEventListener('abort', abort, { once: true })
    socket.once('connect', () => {
      if (signal.aborted || binding(folder, t) !== e.binding || e.delivery !== 'local') return abort()
      try {
        if (!current()) return abort()
      } catch {
        return abort()
      }
      e.delivery = 'sending'
      try {
        persist()
      } catch {
        e.delivery = 'local'
        return abort()
      }
      socket.write(JSON.stringify({ packet: value, mac: signature(g, value) }) + '\n')
    })
    listen(socket, (ack) => {
      if (ack === signature(g, ['accepted', value.id])) e.delivery = 'delivered'
      socket.end()
    })
    socket.once('close', () => {
      signal.removeEventListener('abort', abort)
      if (e.delivery === 'sending') e.delivery = 'uncertain'
      resolve()
    })
  })
}
