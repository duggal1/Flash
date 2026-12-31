import assert from 'node:assert/strict'
import {
  copyFileSync,
  cpSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  symlinkSync,
  unlinkSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import test, { type TestContext } from 'node:test'
import { load } from '../../review/contract.js'
import { Workspace } from '../../review/workspace.js'
import { response } from './driver.js'

function project(t: TestContext) {
  const root = mkdtempSync(join(tmpdir(), 'flash-static-'))
  const folder = join(root, 'site')
  cpSync('tests/cases/project', folder, { recursive: true })
  const file = join(folder, 'flash.review.json')
  copyFileSync('tests/review/examples/price.json', file)
  const w = new Workspace(root, folder, () => {})
  t.after(async () => {
    await w.close()
    rmSync(root, { recursive: true, force: true })
  })
  return { w, folder, file }
}

test('an unmodified pricing site is served from named files and a dirty change invalidates the result', async (t) => {
  const { w, folder } = project(t)
  const first = response.parse(await w.execute(1, { op: 'run', checks: ['candidate/group'] }))
  assert.equal(first.rows[0]?.outcome, 'verified', first.text)
  const price = join(folder, 'price.js')
  const source = readFileSync(price, 'utf8')
  writeFileSync(price, source.replace('>= 6', '> 6'))
  const old = w.snapshot().checks[0]
  assert.ok(old)
  assert.equal(old.outcome, 'superseded')
  assert.notEqual(old.build, first.rows[0]?.build)
  const second = response.parse(await w.execute(2, { op: 'changed' }))
  assert.equal(second.rows[0]?.outcome, 'failed', second.text)
  assert.equal(second.rows[0]?.evidence.filter((e) => !e.matched)[0]?.label, 'Total after discount')
  assert.doesNotMatch(JSON.stringify(w.context()), /groupPrice|\$48/)
  assert.equal(readFileSync('tests/cases/project/price.js', 'utf8'), source)
})

test('missing assets, symlinks, hidden files and writes are refused', async (t) => {
  const { folder, file } = project(t)
  const source = readFileSync(file, 'utf8')
  for (const entry of [
    '.env',
    'not-listed.js',
    '../price.js',
    'other/../../price.js',
    '/etc/hosts',
    'config.json',
  ]) {
    writeFileSync(file, source.replace('site.css', entry))
    assert.throws(() => load(folder))
  }
  writeFileSync(
    file,
    source
      .replace('"op": "click"', '"op": "click", "response": "/send"')
      .replace('"expect":', '"writes": ["/send"], "expect":'),
  )
  assert.throws(() => load(folder))
  writeFileSync(file, source)
  unlinkSync(join(folder, 'site.css'))
  symlinkSync(resolve('tests/cases/project/site.css'), join(folder, 'site.css'))
  assert.throws(() => load(folder))
})

test('actual Flash bundle supports changing planner and retaining that choice between tabs', async (t) => {
  const { folder, file } = project(t)
  cpSync('dist', join(folder, 'app'), { recursive: true })
  writeFileSync(
    file,
    JSON.stringify({
      version: 1,
      project: 'settings',
      sites: [
        {
          id: 'app',
          profile: 'tester',
          fixture: 'offline',
          directory: 'app',
          files: ['index.html', 'logo.svg', ...readdirSync('dist/assets').map((x) => 'assets/' + x)],
        },
      ],
      checks: [
        {
          id: 'planner',
          title: 'Planner selection',
          goal: 'Choose Claude Code and switch back and forth between tabs.',
          steps: [
            { op: 'open', path: '/' },
            { op: 'click', selector: '[aria-label^="Planner:"]' },
            { op: 'click', selector: '[role=option]:has-text("Claude Code")' },
            { op: 'click', selector: '#tab-voice' },
            { op: 'click', selector: '#tab-general' },
          ],
          expect: [
            {
              kind: 'text',
              selector: '[aria-label^="Planner:"]',
              label: 'Current planner',
              equals: 'Claude Code',
            },
          ],
        },
      ],
    }),
  )
  const app = new Workspace(join(folder, 'data'), folder, () => {})
  try {
    const result = response.parse(await app.execute(1, { op: 'run', checks: ['app/planner'] }))
    assert.equal(result.rows[0]?.outcome, 'verified', result.text)
  } finally {
    await app.close()
  }
})
