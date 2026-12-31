/** Paired, alternating test of the browser only. Set FLASH_REFERENCE to a compiled review build. */
import assert from 'node:assert/strict'
import { appendFileSync, rmSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { z } from 'zod'
import { Workspace } from '../../review/workspace.js'
import { response } from './driver.js'
import { fixture } from './fixture.js'

const output = process.argv[2]
if (!output) throw Error('Provide a new JSONL file.')
const count = z.coerce
  .number()
  .int()
  .min(1)
  .max(100)
  .parse(process.argv[3] ?? 10)
const reference = process.env.FLASH_REFERENCE
const implementations: [string, typeof Workspace][] = [['current', Workspace]]
if (reference) {
  const url = pathToFileURL(resolve(reference, 'review/workspace.js')).href
  const source: unknown = await import(url)
  if (
    !source ||
    typeof source !== 'object' ||
    !('Workspace' in source) ||
    typeof source.Workspace !== 'function'
  )
    throw Error('Expected compiled workspace.')
  const constructor = z.custom<typeof Workspace>((x) => typeof x === 'function').parse(source.Workspace)
  implementations.push(['reference', constructor])
}
writeFileSync(output, '', { flag: 'wx', mode: 0o600 })
const fixtures = await Promise.all(implementations.map(() => fixture(1, [{ id: 'test', mode: 'good' }])))
const apps = implementations.map(([name, Review], i) => {
  const f = fixtures[i]
  assert.ok(f)
  return { name, host: new Review(f.root, f.folder, () => {}) }
})
try {
  for (const { host } of apps) await host.ready()
  let task = 0
  const ids = ['export', 'weekly', 'draft', 'mixed']
  for (let i = 0; i < count; i++) {
    for (const key of [...ids.slice(i % 4), ...ids.slice(0, i % 4)]) {
      const checks = (key === 'mixed' ? ids.slice(0, 3) : [key]).map((k) => 'test/' + k)
      for (const { name, host } of i % 2 ? apps.toReversed() : apps) {
        const ready = performance.now()
        await host.ready()
        const { seen } = host.prepare()
        const t = performance.now()
        const outcome = response.parse(await host.apply(++task, { seen, plan: { op: 'run', checks } }))
        const end = performance.now()
        assert.ok(outcome.complete)
        assert.deepEqual(outcome.rows.map((r) => r.key).sort(), checks.toSorted())
        assert.ok(outcome.rows.every((r) => r.outcome === 'verified'))
        appendFileSync(output, JSON.stringify({ name, i, key, setup: t - ready, work: end - t }) + '\n')
      }
    }
  }
  for (const f of fixtures) {
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 4 * count)
    assert.equal(f.first.events.filter((e) => e.file).length, 2 * count)
    assert.ok([...f.first.state.values()].every((s) => s.writes <= 1 && s.sent === 0))
  }
} finally {
  await Promise.all(apps.map((a) => a.host.close()))
  for (const f of fixtures) {
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
}
