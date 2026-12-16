import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { report } from '../scripts/compare.mjs'
test('The window has no borders, outlines or purple', () => {
  const css = readFileSync('ui/style.css', 'utf8')
  assert.doesNotMatch(css, /\bborder(-(top|right|bottom|left|color|width|style|image))?\s*:/)
  assert.doesNotMatch(css, /outline\s*:(?!\s*none)/)
  assert.doesNotMatch(css, /purple|violet|indigo|pixelated/i)
})
test('The window stays one small panel without a dashboard', () => {
  const ui = readFileSync('ui/main.tsx', 'utf8')
  assert.doesNotMatch(ui, /role="tab|<nav|Recent|Haiku|Sonnet|Opus/)
})
test('All four cursor paths have closed geometry and generated Swift output', () => {
  const source = readFileSync('native/Shapes.swift', 'utf8')
  const paths = JSON.parse(readFileSync('public/cursors.json', 'utf8'))
  assert.equal(Object.keys(paths).length, 4)
  for (const [key, d] of Object.entries(paths)) {
    assert.match(d, /^M[0-9. MLHVQC]+Z$/)
    assert.ok(source.includes('case "' + key + '"'))
  }
})
test('Model downloads are pinned by immutable revision and digest', () => {
  const files = JSON.parse(readFileSync('engine/models.json', 'utf8'))
  assert.equal(files.length, 6)
  for (const f of files) {
    assert.match(f.url, /^https:\/\/huggingface\.co\/[\w.-]+\/[\w.-]+\/resolve\/[0-9a-f]{40}\/[\w.-]+$/)
    assert.match(f.sha256, /^[0-9a-f]{64}$/)
  }
})
test('Paired benchmark rejects unmatched or duplicated results and charges failures', () => {
  const a = {
    id: 1,
    product: 'Flash',
    machine: 'M1',
    profile: 'warm',
    deadlineMs: 5000,
    elapsedMs: 1,
    forbidden: true,
    verified: true,
  }
  const b = { ...a, product: 'Skydive', elapsedMs: 1500, forbidden: false }
  assert.throws(() => report([a]))
  assert.throws(() => report([a, b, b]))
  assert.equal(report([a, b]).meanCappedSpeedup, 0.3)
  assert.equal(report([a, b]).flash.successes, 0)
  assert.equal(report([]).status, 'unmeasured')
})
