import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { readdirSync, readFileSync, rmSync } from 'node:fs'
import { join, resolve } from 'node:path'
import test from 'node:test'
import { z } from 'zod'
import { binding, receive } from '../../review/channel.js'
import { key, targets } from '../../review/contract.js'
import { Workspace } from '../../review/workspace.js'
import { fixture } from './fixture.js'
import { response } from './driver.js'

test('one disposable receiver process gets one structured packet, even when delivery is repeated', async () => {
  const f = await fixture(75, [{ id: 'app', mode: 'duplicate' }])
  const w = new Workspace(f.root, f.folder, () => {})
  const session =
    process.env.FLASH_SESSION_TEST === '1' ? process.env.CODEX_THREAD_ID : 'disposable-session'
  if (!session) throw Error('A local Codex thread is required for this check.')
  const receiver = spawn(
    process.execPath,
    [resolve(process.env.FLASH_RECEIVER ?? 'review/dist/receive.js'), 'app/export', 'disposable-turn'],
    {
      cwd: f.folder,
      env: { CODEX_THREAD_ID: session },
      stdio: ['ignore', 'pipe', 'pipe'],
    },
  )
  let output = ''
  receiver.stdout.setEncoding('utf8').on('data', (chunk: string) => {
    output += chunk
  })
  const closed = once(receiver, 'close')
  try {
    const [ready] = await once(receiver.stderr, 'data', { signal: AbortSignal.timeout(4000) })
    assert.match(String(ready), /Waiting for a finding/)
    const checks = ['app/export']
    const failure = response.parse(await w.execute(1, { op: 'run', checks }))
    assert.equal(failure.rows[0]?.outcome, 'failed')
    const both = await Promise.all([2, 3].map((i) => w.execute(i, { op: 'deliver', checks })))
    assert.ok(both.map((r) => response.parse(r)).some((r) => r.complete))
    assert.equal((await closed)[0], 0)
    const receipt = z
      .strictObject({
        source: z.literal('Flash'),
        check: z.literal('app/export'),
        build: z.literal('app-75'),
        operation: z.uuid(),
        version: z.literal(1),
        failedExpectations: z.tuple([z.strictObject({ index: z.literal(1), method: z.literal('csv') })]),
        counts: z.strictObject({
          selected: z.literal(3),
          downloaded: z.literal(3),
          missing: z.literal(1),
          extra: z.literal(1),
        }),
      })
      .parse(JSON.parse(output))
    assert.equal(receipt.version, failure.rows[0]?.version)
    if (process.env.FLASH_SESSION_TEST === '1')
      console.log('Local receiver output', receipt.check, receipt.counts)
    const again = response.parse(await w.execute(4, { op: 'deliver', checks }))
    assert.equal(again.rows[0]?.delivery, 'delivered')
    assert.equal(output.trim().split('\n').length, 1)
    const dir = join(f.root, 'reviews')
    assert.doesNotMatch(
      readFileSync(join(dir, readdirSync(dir)[0] ?? ''), 'utf8'),
      /disposable-turn|disposable-session|secret/,
    )
  } finally {
    if (receiver.exitCode === null) receiver.kill()
    await w.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})

test('replacement or absent receiver never inherits authority and a lost receipt never retries', async () => {
  const f = await fixture(65, [{ id: 'app', mode: 'lost-draft' }])
  const w = new Workspace(f.root, f.folder, () => {})
  const target = targets(f.manifest).find((t) => key(t) === 'app/draft')
  assert.ok(target)
  const checks = ['app/draft']
  let received = 0
  const controller = new AbortController()
  let notify = () => {}
  const ready = new Promise<void>((r) => {
    notify = r
  })
  const done = receive(
    f.folder,
    target,
    'a',
    't',
    () => {
      received++
      throw Error('The receipt was lost.')
    },
    notify,
    controller.signal,
  ).then(
    () => false,
    () => true,
  )
  try {
    await ready
    assert.throws(
      () =>
        receive(
          f.folder,
          target,
          'other',
          'turn',
          () => {},
          () => {},
        ),
      /already waiting/,
    )
    assert.ok(binding(f.folder, target))
    await w.execute(1, { op: 'run', checks })
    const task = await w.execute(2, { op: 'deliver', checks })
    assert.equal(response.parse(task).rows[0]?.delivery, 'uncertain')
    assert.equal(await done, true)
    assert.equal(binding(f.folder, target), undefined)
    await w.execute(3, { op: 'deliver', checks })
    assert.equal(received, 1)
    assert.equal(w.snapshot().checks.find((r) => r.key === 'app/draft')?.delivery, 'uncertain')
  } finally {
    controller.abort()
    await done
    await w.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})

test('external navigation and blocked writes never reach the simulated outbox', async () => {
  const f = await fixture(32, [{ id: 'sample', mode: 'external' }])
  const w = new Workspace(f.root, f.folder, () => {})
  try {
    const result = response.parse(await w.execute(1, { op: 'run', checks: ['sample/draft'] }))
    assert.equal(result.rows[0]?.outcome, 'unknown')
    assert.equal(f.first.events.filter((e) => e.method === 'POST').length, 0)
    assert.ok([...f.first.state.values()].every((s) => !s.sent))
  } finally {
    await w.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})
