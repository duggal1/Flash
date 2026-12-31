import type { Interruptions } from './interruptions.js'
import { asset } from './static.js'
import { request } from 'node:http'
import { identity, identityOf, Missing, type Target } from './contract.js'
import type { Route } from 'playwright-core'

export type Run = {
  target: Target
  operation: string
  signal: AbortSignal
  interruptions: Interruptions
  beforeWrite: (path: string) => void
  rejectedWrite?: () => void
}
const maxBytes = 4 * 1024 * 1024
const limits = new WeakMap<Run, { requests: number; bytes: number }>()
function allowance(run: Run) {
  const current = limits.get(run) ?? { requests: 0, bytes: 0 }
  limits.set(run, current)
  if (++current.requests > 160) throw new Missing('Too many requests for a single check.')
  return (size: number) => {
    current.bytes += size
    if (current.bytes > 24 * 1024 * 1024) throw new Missing('The preview exceeded the download limit.')
  }
}
const manifest = '/.well-known/flash-review'
const mime =
  /^(application\/(json|javascript|octet-stream|wasm)|text\/(html|css|plain|javascript|csv)|image\/(png|jpeg|gif|webp|svg\+xml)|font\/woff2?)(;|$)/i

export function origin(run: Run): string {
  return run.target.preview.port
    ? 'http://127.0.0.1:' + run.target.preview.port
    : 'https://flash-review.invalid'
}

type Response = { status: number; body: Buffer; headers: Record<string, string> }

function headersFor(content: string): Record<string, string> {
  return {
    'content-type': mime.test(content) ? content : 'application/octet-stream',
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer',
    'permissions-policy':
      'microphone=(), camera=(), geolocation=(), clipboard-read=(), clipboard-write=()',
    'content-security-policy':
      "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; form-action 'self'; object-src 'none'; base-uri 'none'; frame-src 'none'; worker-src 'none'",
  }
}

// The browser never contacts the preview directly. Only the opted-in loopback
// port is reachable here. The test application scopes storage by operation.
async function local(
  run: Run,
  path: string,
  method = 'GET',
  data?: Buffer,
  type?: string,
): Promise<Response> {
  run.signal.throwIfAborted()
  const count = allowance(run)
  if (!run.target.preview.port) {
    if (method !== 'GET') throw new Missing('Static reviews cannot submit to a server.')
    const found = asset(run.target.preview, path)
    if (!found) throw new Missing('A required static file was missing.')
    count(found.body.length)
    return { status: 200, headers: headersFor(found.content), body: found.body }
  }
  if (data && data.length > 256 * 1024) throw new Missing('Request too large.')
  if (method !== 'GET' && (method !== 'POST' || !run.target.check.writes.includes(path)))
    throw new Missing('That write is outside the check.')
  const { profile, fixture, build } = run.target.preview
  const headers: Record<string, string> = {
    'x-flash-project': run.target.project,
    'x-flash-operation': run.operation,
    'x-flash-profile': profile,
    'x-flash-fixture': fixture,
    'x-flash-build': build,
    'accept-encoding': 'identity',
  }
  if (data) {
    headers['content-type'] = type ?? 'application/octet-stream'
    headers['content-length'] = String(data.length)
  }
  if (method === 'POST') run.beforeWrite(path)
  const timeout = new AbortController()
  const clear = run.interruptions.deadline(4000, () => timeout.abort())
  return new Promise<Response>((resolve, reject) => {
    const req = request(
      {
        hostname: '127.0.0.1',
        port: run.target.preview.port,
        path,
        method,
        headers,
        signal: AbortSignal.any([run.signal, timeout.signal]),
      },
      (res) => {
        const status = res.statusCode ?? 0
        if (res.headers['x-flash-build'] !== build || (status >= 300 && status < 400)) {
          res.destroy()
          return reject(new Missing('Preview changed or redirected.'))
        }
        const chunks: Buffer[] = []
        let size = 0
        res.on('data', (b: Buffer) => {
          try {
            count(b.length)
          } catch {
            res.destroy(new Missing('The preview exceeded the download limit.'))
            return
          }
          size += b.length
          if (size > maxBytes) res.destroy(new Missing('Response too large.'))
          else chunks.push(b)
        })
        res.on('error', reject)
        res.on('end', () => {
          const content = res.headers['content-type'] ?? 'application/octet-stream'
          const safe = headersFor(content)
          if (res.headers['content-disposition']?.startsWith('attachment'))
            safe['content-disposition'] = 'attachment'
          resolve({ status, headers: safe, body: Buffer.concat(chunks) })
        })
      },
    )
    req.on('error', () => reject(new Missing('A preview request was interrupted.')))
    req.end(data)
  }).finally(clear)
}

export async function record(run: Run, path: string): Promise<unknown> {
  const response = await local(run, path)
  if (response.status !== 200 || !response.headers['content-type']?.startsWith('application/json'))
    throw new Missing('No saved record available.')
  return JSON.parse(response.body.toString('utf8'))
}

export async function verifyIdentity(run: Run): Promise<void> {
  if (!run.target.preview.port) {
    if (!asset(run.target.preview, '/')) throw new Missing('Static build unavailable.')
    return
  }
  const seen = identity.safeParse(await record(run, manifest))
  const expected = identityOf(run.target)
  if (
    !seen.success ||
    seen.data.project !== expected.project ||
    seen.data.build !== expected.build ||
    seen.data.fixture !== expected.fixture ||
    seen.data.profile !== expected.profile
  )
    throw new Missing('Wrong project, build, test profile or data.')
}

export async function serve(run: Run, route: Route): Promise<void> {
  const req = route.request()
  const url = new URL(req.url())
  if (url.origin !== origin(run) || url.username || url.password || url.pathname === manifest)
    throw new Missing('Blocked a request outside this preview.')
  if (req.method() === 'POST') {
    let seen: number
    do {
      await run.interruptions.wait(run.signal)
      seen = run.interruptions.generation
      await verifyIdentity(run)
    } while (run.interruptions.pending || seen !== run.interruptions.generation)
  }
  const response = await local(
    run,
    url.pathname + url.search,
    req.method(),
    req.postDataBuffer() ?? undefined,
    req.headers()['content-type'],
  )
  run.signal.throwIfAborted()
  if (req.method() === 'POST' && (response.status < 200 || response.status >= 300)) run.rejectedWrite?.()
  await route.fulfill(response)
}
