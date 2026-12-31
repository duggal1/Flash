import { chmodSync, copyFileSync, cpSync, lstatSync, mkdirSync, readdirSync } from 'node:fs'
import { join, relative } from 'node:path'

// Keep browser installation scripts and development dependencies out of the app.
const target = process.argv[2]
if (!target) throw Error('Supply a new Resources/review directory')
mkdirSync(target)
for (const file of readdirSync('review/dist')) {
  if (file.endsWith('.js')) copyFileSync(join('review/dist', file), join(target, file))
}
copyFileSync('review/package.json', join(target, 'package.json'))

const files = new Map([
  [
    'playwright-core',
    ['index.js', 'index.mjs', 'lib', 'browsers.json', 'NOTICE', 'ThirdPartyNotices.txt'],
  ],
  ['csv-parse', ['lib']],
  ['zod', ['index.js', 'v4']],
])
for (const [dependency, parts] of files) {
  const dir = join('node_modules', dependency)
  const destination = join(target, dir)
  mkdirSync(destination, { recursive: true })
  for (const part of [...parts, 'package.json', 'LICENSE']) {
    cpSync(join(dir, part), join(destination, part), {
      recursive: true,
      filter(file) {
        if (lstatSync(file).isSymbolicLink()) throw Error('Linked runtime file in ' + dependency)
        if (relative(dir, file) === 'lib/xdg-open') return false
        return !/\.(?:ts|cts|map|cjs)$/.test(file) || dependency === 'playwright-core'
      },
    })
  }
}
function readOnlyResources(dir) {
  for (const item of readdirSync(dir, { withFileTypes: true })) {
    const file = join(dir, item.name)
    if (item.isDirectory()) readOnlyResources(file)
    else chmodSync(file, 0o644)
  }
}
readOnlyResources(target)
