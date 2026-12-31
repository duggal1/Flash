import assert from 'node:assert/strict'
import {
  existsSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  symlinkSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import test from 'node:test'
import { digest, key, load, revision, targets } from '../../review/contract.js'
import { exportEvidence } from '../../review/evidence.js'
import { Ledger } from '../../review/ledger.js'
import { Slots } from '../../review/slots.js'
import { Workspace } from '../../review/workspace.js'
import { fixture } from './fixture.js'

test('CSV comparison is order independent, preserves leading zeroes and handles duplicates', () => {
  const fields = { kind: 'csv' as const, column: 'ID', ids: ['1', '01', '03'], label: 'IDs' }
  const file = (body: string) => Buffer.from('\uFEFFID,Name\r\n' + body)
  assert.ok(exportEvidence(fields, fields.ids, file('01,"One, A"\r\n1,"One\nA"\r\n03,B')).matched)
  assert.throws(() => exportEvidence(fields, ['1', '1', '03'], file('1,A\n1,A\n03,B')))
  assert.throws(() => exportEvidence(fields, fields.ids))
  for (const body of [
    'ID,ID\n1,1',
    'ID\n"unterminated',
    'Name\n1',
    'ID\n=A1',
    'ID\n',
    'ID,Name\n1',
    'ID,Name\n,A',
    'ID\n\x00',
    'ID\n' + '1\n'.repeat(5001),
  ]) {
    if (body === 'ID\n')
      assert.equal(exportEvidence(fields, fields.ids, Buffer.from(body)).matched, false)
    else assert.throws(() => exportEvidence(fields, fields.ids, Buffer.from(body)))
  }
  const extra = exportEvidence(fields, fields.ids, file('01,A\n03,B\n01,C\nprivate-record,Secret'))
  assert.deepEqual(extra.counts, { selected: 3, downloaded: 4, missing: 1, extra: 2 })
  assert.equal(extra.matched, false)
  assert.doesNotMatch(JSON.stringify(extra), /private-record|Secret/)
})

test('all 720 permutations of six selected IDs pass, all pair substitutions fail', () => {
  const ids = ['1', '01', 'A', 'a', 'Z', '7']
  let trials = 0
  function check(order: string[], rest: string[]) {
    if (rest.length) {
      for (const id of rest)
        check(
          [...order, id],
          rest.filter((s) => s !== id),
        )
      return
    }
    const score = (rows: string[]) =>
      exportEvidence(
        { kind: 'csv', column: 'id', label: 'orders', ids },
        ids,
        Buffer.from('id\n' + rows.join('\n')),
      )
    assert.equal(score(order).matched, true)
    for (let i = 0; i < order.length; i++) {
      const copy = order.toSpliced(i, 1, order[(i + 1) % order.length] ?? '')
      assert.equal(score(copy).matched, false)
    }
    trials++
  }
  check([], ids)
  assert.equal(trials, 720)
})

test('manifest identities are canonical, route changes rebind, ports do not alter evidence', async (t) => {
  const f = await fixture(91, [{ id: 'app', mode: 'good' }])
  t.after(() => {
    f.stop()
    rmSync(f.root, { recursive: true, force: true })
  })
  const manifest = join(f.folder, 'flash.review.json')
  const a = targets(f.manifest)[0]
  const b = targets(load(f.folder))[0]
  assert.ok(a && b)
  assert.equal(digest(a), digest(b))
  const moved = { ...a, preview: { ...a.preview, port: a.preview.port + 1 } }
  assert.equal(revision(a), revision(moved))
  assert.notEqual(digest(a), digest(moved))
  for (const path of [
    '//other.test',
    '/../token',
    '/a#frag',
    'http://test',
    '/with space',
    '/a\\b',
    '/bad\narg',
    '/%2e%2e/f',
  ]) {
    const changed = { ...a.check, steps: [{ op: 'open', path }, ...a.check.steps.slice(1)] }
    writeFileSync(manifest, JSON.stringify({ ...f.manifest, checks: [changed] }))
    assert.throws(() => load(f.folder))
  }
  const cases = [
    { ...a.check, shell: 'echo forbidden' },
    { ...a.check, writes: ['/send'] },
    { ...a.check, steps: [...a.check.steps, { op: 'click', selector: 'a', response: '/send' }] },
    {
      ...a.check,
      steps: [
        { op: 'open', path: '/' },
        { op: 'download', selector: 'a' },
      ],
    },
  ]
  for (const change of cases) {
    writeFileSync(manifest, JSON.stringify({ ...f.manifest, checks: [change] }))
    assert.throws(() => load(f.folder))
  }
  writeFileSync(manifest, ' '.repeat(262145))
  assert.throws(() => load(f.folder))
  unlinkSync(manifest)
  const linked = join(f.root, 'other.json')
  writeFileSync(linked, JSON.stringify(f.manifest))
  symlinkSync(linked, manifest)
  assert.throws(() => load(f.folder))
})

test('restart fences attempted writes and unresolved delivery and expires old evidence', async (t) => {
  const f = await fixture(11, [{ id: 'app', mode: 'good' }])
  t.after(() => {
    f.stop()
    rmSync(f.root, { recursive: true, force: true })
  })
  const item = targets(f.manifest)[0]
  assert.ok(item)
  const open = () => new Ledger(f.root, f.folder, item.project)
  const before = open()
  const made = before.begin(item)
  made.attempted = true
  made.delivery = 'sending'
  before.save()
  const after = open()
  const found = after.latest(key(item))
  assert.ok(found)
  assert.equal(found.outcome, 'unknown')
  assert.equal(found.delivery, 'uncertain')
  assert.equal(found.operation, made.operation)
  assert.ok(found.attempted)
  const dir = join(f.root, 'reviews')
  const file = join(dir, readdirSync(dir)[0] ?? '')
  assert.equal(statSync(dir).mode & 0o777, 0o700)
  assert.equal(statSync(file).mode & 0o777, 0o600)
  assert.doesNotMatch(readFileSync(file, 'utf8'), /\/invoices\/|data-id|#download/)
  found.at = Date.now() - 8 * 24 * 60 * 60 * 1000
  after.save()
  assert.equal(open().latest(key(item)), undefined)
  after.clear()
  assert.ok(!existsSync(file))
  writeFileSync(file, '{')
  assert.throws(open, /could not be read/)
})

test('ignore extra planner fields and outdated decisions by refusing the entire batch', async (t) => {
  const f = await fixture(10, [{ id: 'app', mode: 'good' }])
  const w = new Workspace(f.root, f.folder, () => {})
  t.after(async () => {
    await w.close()
    f.stop()
    rmSync(f.root, { recursive: true, force: true })
  })
  const { seen, context } = w.prepare()
  assert.doesNotMatch(
    JSON.stringify(context),
    /Draft for order|\/api\/|#save|orders10|shopper10|data-id|127\.0\.0\.1/,
  )
  for (const plan of [
    { op: 'run', checks: ['app/draft', 'not/in/catalog'] },
    { op: 'run', checks: ['app/draft', 'app/draft'] },
    { op: 'run', checks: ['app/draft'], run: 'anything' },
    { op: 'unsupported' },
    { op: 'deliver', checks: ['app/draft'] },
    { op: 'run', checks: [] },
    { op: 'recover', checks: ['app/draft'] },
    { op: 'deliver', checks: ['app/draft', 'app/weekly'] },
    { op: 'repeat', checks: ['app/weekly'] },
    { op: 'leave', replace: ['app/draft'] },
  ])
    await assert.rejects(w.apply(1, { plan, seen }))
  f.first.change('other', 'good')
  f.save()
  await assert.rejects(
    w.apply(2, { plan: { op: 'run', checks: ['app/draft'] }, seen }),
    /changed while planning/,
  )
  assert.equal(f.first.events.length, 0)
})

test('a single FIFO limit bounds visits from independent requests and frees rejected slots', async () => {
  const slots = new Slots(3)
  let active = 0,
    peak = 0
  const order: number[] = []
  const runs = Array.from({ length: 60 }, (_, index) =>
    slots.use(async () => {
      peak = Math.max(peak, ++active)
      order.push(index)
      await new Promise<void>((done) => setImmediate(done))
      active--
      if (index % 5 === 0) throw Error('interrupted')
    }),
  )
  const result = await Promise.allSettled(runs)
  assert.equal(result.filter((r) => r.status === 'rejected').length, 12)
  assert.equal(peak, 3)
  assert.equal(active, 0)
  assert.deepEqual(
    order,
    Array.from({ length: 60 }, (_, index) => index),
  )
})
