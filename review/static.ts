import { createHash } from 'node:crypto'
import { closeSync, constants, fstatSync, openSync, readFileSync, realpathSync } from 'node:fs'
import { extname, join } from 'node:path'

const types = new Map([
  ['.html', 'text/html; charset=utf-8'],
  ['.css', 'text/css; charset=utf-8'],
  ['.js', 'text/javascript; charset=utf-8'],
  ['.mjs', 'text/javascript; charset=utf-8'],
  ['.png', 'image/png'],
  ['.webp', 'image/webp'],
  ['.svg', 'image/svg+xml'],
  ['.jpg', 'image/jpeg'],
  ['.jpeg', 'image/jpeg'],
  ['.woff2', 'font/woff2'],
  ['.csv', 'text/csv; charset=utf-8'],
])
type Asset = { content: string; body: Buffer }
type Snapshot = Map<string, Asset>
const snapshots = new WeakMap<object, Snapshot>()

export type Site = { id: string; profile: string; fixture: string; directory: string; files: string[] }

export function staticPreview(root: string, site: Site, index: number, budget: { remaining: number }) {
  const snapshot: Snapshot = new Map()
  const hash = createHash('sha256')
  const folder = realpathSync(root)
  function relative(path: string) {
    return path.split('/').every((p) => /^[a-zA-Z0-9_][a-zA-Z0-9._-]*$/.test(p))
  }
  if (site.directory !== '.' && !relative(site.directory)) throw Error('Invalid static preview folder.')
  for (const name of site.files.slice().sort()) {
    const content = types.get(extname(name).toLowerCase())
    const route = '/' + name
    if (!content || !relative(name) || snapshot.has(route)) throw Error('Invalid static asset list.')
    const file = join(folder, site.directory, name)
    if (realpathSync(file) !== file) throw Error('Static assets must be inside the selected project.')
    const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
    try {
      const st = fstatSync(fd)
      if (!st.isFile() || st.nlink !== 1 || st.size > 4 * 1024 * 1024 || st.size > budget.remaining)
        throw Error('Invalid or oversized static asset.')
      const body = readFileSync(fd)
      if (body.length !== st.size || realpathSync(file) !== file)
        throw Error('The build changed during loading.')
      hash.update(JSON.stringify([route, body.length])).update(body)
      budget.remaining -= body.length
      snapshot.set(route, { body, content })
    } finally {
      closeSync(fd)
    }
  }
  if (!snapshot.has('/index.html')) throw Error('Include index.html in the static asset list.')
  const preview = {
    id: site.id,
    profile: site.profile,
    fixture: site.fixture,
    build: hash.digest('hex'),
    port: 0,
    site: index + 1,
  }
  snapshots.set(preview, snapshot)
  return preview
}

export function asset(preview: object, path: string): Asset | undefined {
  const name = path.split('?')[0] ?? ''
  return snapshots.get(preview)?.get(name === '/' ? '/index.html' : name)
}
