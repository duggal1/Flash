import test, { type TestContext } from 'node:test'
import assert from 'node:assert/strict'
import { readdirSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { Workspace } from '../../review/workspace.js'
import { BrowserPool } from '../../review/browser.js'
import { fixture, type Setup } from './fixture.js'
import { response } from './driver.js'

async function session(t: TestContext, mode: Setup['mode'] = 'good') {
  const f = await fixture(321, [{ id: 'shop', mode }])
  const host = new Workspace(f.root, f.folder, () => {})
  t.after(async () => {
    await host.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  })
  return { host, f }
}

test('matching pre-existing data cannot prove a rejected save, including on restart', async (t) => {
  const { host, f } = await session(t, 'already-off')
  const checks = ['shop/weekly']
  const result = response.parse(await host.execute(1, { op: 'run', checks }))
  assert.equal(result.rows[0]?.outcome, 'unknown')
  assert.match(result.text, /rejected a save/)
  await host.close()
  const fresh = new Workspace(f.root, f.folder, () => {})
  try {
    const read = response.parse(await fresh.execute(2, { op: 'recover', checks }))
    assert.equal(read.rows[0]?.outcome, 'unknown')
    assert.match(read.text, /rejected a save/)
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 1)
  } finally {
    await fresh.close()
  }
})

test('missing file stays unknown and cannot become a delivered failure', async (t) => {
  const { host } = await session(t, 'no-file')
  const checks = ['shop/export']
  const r = response.parse(await host.execute(3, { op: 'run', checks }))
  assert.equal(r.rows[0]?.outcome, 'unknown')
  assert.ok(!r.complete)
  assert.match(r.text, /unverified/)
  assert.doesNotMatch(r.text, /passed/)
  await assert.rejects(host.execute(4, { op: 'deliver', checks }))
  await assert.rejects(host.execute(5, { op: 'recover', checks }), /interrupted|read-only/)
})

test('a late old response cannot erase the result on the new build', async (t) => {
  const { host, f } = await session(t)
  const checks = ['shop/export']
  const slow = f.first.hold('/export?')
  t.after(slow.release)
  const pending = host.execute(12, { op: 'run', checks })
  await slow.arrived
  const old = host.snapshot().checks[0]
  assert.ok(old)
  f.first.change('next-version', 'missing')
  f.save()
  const state = host.snapshot().checks[0]
  assert.equal(state?.outcome, 'superseded')
  assert.equal(state?.observedBuild, old.build)
  const latest = response.parse(await host.execute(13, { op: 'changed' }))
  assert.equal(latest.rows[0]?.outcome, 'failed')
  slow.release()
  assert.equal(response.parse(await pending).stopped, true)
  const after = host.snapshot().checks[0]
  assert.equal(after?.outcome, 'failed')
  assert.equal(after?.build, 'next-version')
  assert.ok((after?.version ?? 0) > (old.version ?? 0))
  assert.equal(response.parse(host.report([{ key: old.key, version: old.version }])).stopped, true)
})

test('a cancellation after POST forces readback of the same operation', async (t) => {
  const { host, f } = await session(t)
  const checks = ['shop/draft']
  const slow = f.first.hold('/draft/')
  t.after(slow.release)
  const pending = host.execute(31, { op: 'run', checks })
  await slow.arrived
  host.cancel(31)
  slow.release()
  assert.equal(response.parse(await pending).stopped, true)
  assert.equal(host.snapshot().checks.find((r) => r.key === checks[0])?.outcome, 'unknown')
  await assert.rejects(host.execute(32, { op: 'run', checks }), /unconfirmed/)
  const recovered = response.parse(await host.execute(33, { op: 'recover', checks }))
  assert.equal(recovered.rows[0]?.outcome, 'verified')
  assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 1)
  assert.equal(f.first.state.size, 1)
})

test('old evidence cannot be sent after a newer failure or an edit during planning', async (t) => {
  const { host, f } = await session(t, 'duplicate')
  const checks = ['shop/export']
  await host.execute(1, { op: 'run', checks })
  const prepared = host.prepare()
  await host.execute(2, { op: 'run', checks })
  const plan = { op: 'deliver', checks }
  await assert.rejects(host.apply(3, { plan, seen: prepared.seen }), /changed before delivery/)
  const fresh = host.prepare()
  f.first.change('changed', 'good')
  f.save()
  await assert.rejects(host.apply(4, { plan, seen: fresh.seen }), /changed while planning/)
})

test('saving and adding examples survives restart and cannot silently accept a new definition', async (t) => {
  const { host, f } = await session(t)
  await host.execute(8, { op: 'run', checks: ['shop/draft'] })
  await host.execute(9, { op: 'save' })
  await host.execute(10, { op: 'save', checks: ['shop/export'], append: true })
  await host.close()
  const again = new Workspace(f.root, f.folder, () => {})
  try {
    f.first.change('v2', 'missing')
    f.save()
    assert.deepEqual(again.snapshot().saved, ['shop/draft', 'shop/export'])
    const rerun = response.parse(await again.execute(11, { op: 'repeat', failuresOnly: true }))
    assert.equal(rerun.rows.length, 2)
    assert.match(rerun.text, /Invoice export/)
    assert.doesNotMatch(rerun.text, /Draft/)
    const scan = response.parse(await again.execute(12, { op: 'status' }))
    assert.equal(scan.text, rerun.text)
    const stored = join(f.root, 'reviews')
    const raw = readFileSync(join(stored, readdirSync(stored)[0] ?? ''), 'utf8')
    assert.ok(!raw.includes(f.draft))
    assert.doesNotMatch(raw, /\/api\/status|\/invoices\/1|#one/)
    const change = f.manifest.checks.find((c) => c.id === 'draft')
    assert.ok(change)
    change.goal = 'A different test'
    f.save()
    const count = f.first.events.length
    await assert.rejects(again.execute(13, { op: 'repeat' }), /example changed/)
    assert.equal(f.first.events.length, count)
    again.clear()
    await assert.rejects(again.execute(14, { op: 'repeat' }))
    assert.equal(
      again.snapshot().checks.every((r) => r.outcome === 'unchecked'),
      true,
    )
  } finally {
    await again.close()
  }
  assert.deepEqual(readdirSync(join(f.root, 'reviews')), [])
})

test('a changed requirement preserves sibling selections and a saved example can run alongside a new one', async (t) => {
  const { host, f } = await session(t)
  await host.ready()
  await host.execute(1, { op: 'run', checks: ['shop/weekly', 'shop/export'], save: 'replace' })
  await host.execute(2, { op: 'run', checks: ['shop/alerts'], replace: ['shop/weekly'] })
  assert.deepEqual(host.context().last, ['shop/export', 'shop/alerts'])
  await host.execute(3, { op: 'save' })
  await host.execute(4, { op: 'run', checks: ['shop/draft'], save: 'append' })
  assert.deepEqual(host.snapshot().saved, ['shop/export', 'shop/alerts', 'shop/draft'])
  f.first.change('v2', 'duplicate')
  f.save()
  const repeat = response.parse(await host.execute(5, { op: 'repeat' }))
  assert.deepEqual(
    repeat.rows.map((row) => row.outcome),
    ['failed', 'verified', 'verified'],
  )
  const before = f.first.events.length
  const details = await host.execute(6, { op: 'status', checks: ['shop/export'] })
  assert.ok('reveal' in details && details.reveal === 'shop/export')
  assert.equal(f.first.events.length, before)
  await assert.rejects(host.execute(7, { op: 'status', checks: ['shop/alerts'], save: 'append' }))
})

test('changing a build before Save prevents the POST even when the browser already loaded the form', async (t) => {
  const { host, f } = await session(t)
  const gate = f.first.hold('/compose')
  t.after(gate.release)
  const task = host.execute(31, { op: 'run', checks: ['shop/draft'] })
  await gate.arrived
  f.first.config.build = 'v3'
  f.save()
  gate.release()
  await task
  assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 0)
  assert.ok(host.snapshot().checks.every((r) => r.outcome !== 'verified'))
})

test('global stop removes queued and active jobs before any new settings dispatch', async (t) => {
  const { host, f } = await session(t)
  const gates = [f.first.hold('/settings'), f.first.hold('/invoices/'), f.first.hold('/compose')]
  const first = host.execute(1, { op: 'run', checks: ['shop/weekly', 'shop/export', 'shop/draft'] })
  const second = host.execute(2, { op: 'run', checks: ['shop/alerts'] })
  await Promise.all(gates.map((g) => g.arrived))
  assert.equal(f.first.state.size, 3)
  assert.throws(() => host.clear())
  host.cancel()
  for (const g of gates) g.release()
  const results = await Promise.all([first, second])
  assert.ok(results.every((r) => response.parse(r).stopped))
  assert.equal(f.first.state.size, 3)
  assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 0)
  assert.ok(host.snapshot().checks.every((r) => r.outcome === 'stopped'))
})

test('a lost browser is discarded and a new context has no existing pages', async () => {
  const pool = new BrowserPool()
  try {
    const a = await pool.ready()
    assert.equal(await pool.ready(), a)
    await a.newPage()
    await a.close()
    const b = await pool.ready()
    assert.notEqual(b, a)
    assert.equal(b.contexts().length, 0)
    assert.equal(b.isConnected(), true)
  } finally {
    await pool.close()
  }
})
