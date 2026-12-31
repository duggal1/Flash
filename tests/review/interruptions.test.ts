import assert from 'node:assert/strict'
import { rmSync } from 'node:fs'
import test from 'node:test'
import { setTimeout as delay } from 'node:timers/promises'
import { Interruptions } from '../../review/interruptions.js'
import { Workspace } from '../../review/workspace.js'
import { response } from './driver.js'
import { fixture } from './fixture.js'

test('speech and a queued decision form one uninterrupted hold, bounded by cancellation', async () => {
  const flow = new Interruptions()
  const stop = new AbortController()
  let fired = false
  flow.hold(0)
  const clear = flow.deadline(20, () => {
    fired = true
  })
  flow.hold(9)
  const wait = flow.wait(stop.signal)
  flow.resume(0)
  await delay(50)
  assert.equal(fired, false)
  stop.abort()
  await assert.rejects(wait)
  flow.resume(9)
  await delay(50)
  assert.ok(fired)
  clear()
  flow.hold(1)
  flow.hold(1)
  assert.equal(flow.generation, 2)
  flow.resume(1)
  assert.equal(flow.pending, false)
})

test('a correction during navigation blocks a newly ready POST and preserves the independent file', async () => {
  const f = await fixture(79, [{ id: 'shop', mode: 'good' }])
  const log: { task: number; kind: string }[] = []
  const host = new Workspace(f.root, f.folder, (task, kind) => log.push({ task, kind }))
  const form = f.first.hold('/settings')
  const file = f.first.hold('/export?')
  try {
    const pending = host.execute(1, { op: 'run', checks: ['shop/weekly', 'shop/export'] })
    await Promise.all([form.arrived, file.arrived])
    host.interruptions.hold(0)
    form.release()
    await delay(4250)
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 0)
    assert.equal(host.snapshot().checks.find((c) => c.key === 'shop/weekly')?.outcome, 'running')
    host.interruptions.hold(2)
    host.interruptions.resume(0)
    const stopped = await host.execute(2, { op: 'stop', checks: ['shop/weekly'] })
    host.interruptions.resume(2)
    file.release()
    assert.equal(response.parse(stopped).complete, true)
    const result = response.parse(await pending)
    assert.deepEqual(
      result.rows.map((r) => [r.key, r.outcome]),
      [['shop/export', 'verified']],
    )
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 0)
    assert.deepEqual(
      log.filter((e) => e.kind === 'write' || e.kind === 'barrier'),
      [{ kind: 'barrier', task: 2 }],
    )
  } finally {
    form.release()
    file.release()
    await host.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})

test('independent speech resumes the check with a single write after the new decision', async () => {
  const f = await fixture(3, [{ id: 'a', mode: 'good' }])
  const host = new Workspace(f.root, f.folder, () => {})
  const form = f.first.hold('/settings')
  try {
    const task = host.execute(1, { op: 'run', checks: ['a/weekly'] })
    await form.arrived
    host.interruptions.hold(42)
    form.release()
    await delay(500)
    assert.ok(f.first.events.every((e) => e.method === 'GET'))
    host.interruptions.resume(42)
    assert.equal(response.parse(await task).rows[0]?.outcome, 'verified')
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 1)
  } finally {
    form.release()
    await host.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})
