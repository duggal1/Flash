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
test('Every cursor path have closed geometry and generated Swift output', () => {
  const source = readFileSync('native/Shapes.swift', 'utf8')
  const paths = JSON.parse(readFileSync('public/cursors.json', 'utf8'))
  assert.equal(Object.keys(paths).length, 6)
  for (const [key, d] of Object.entries(paths)) {
    assert.match(d, /^M[0-9. MLHVQC]+Z$/)
    assert.ok(source.includes('case "' + key + '"'))
  }
})
test('Only Moonshine Streaming Medium and Phonon are pinned by version and digest', () => {
  const files = JSON.parse(readFileSync('engine/models.json', 'utf8'))
  assert.equal(files.filter(f => f.role === 'speak').length, 5)
  assert.equal(files.filter(f => f.role === 'listen').length, 8)
  assert.equal(new Set(files.map(f => f.url)).size, 13)
  for (const f of files) {
    if (f.role === 'listen') {
      assert.match(f.url, /^https:\/\/download\.moonshine\.ai\/model\/medium-streaming-en\/quantized_26_11_02\/[\w.-]+$/)
    } else assert.match(f.url, /^https:\/\/huggingface\.co\/[\w.-]+\/[\w.-]+\/resolve\/[0-9a-f]{40}\/(?:voices\/)?[\w.-]+$/)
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

test('The desktop handle exists before the microphone opens', () => {
  const main = readFileSync('src-tauri/src/main.rs', 'utf8')
  const at = (text) => {
    assert.equal(main.split(text).length, 2, text)
    return main.indexOf(text)
  }
  // Inside `setup` it would be set only by `run`, after the first native call.
  assert.ok(at('.expect("Flash could not start")') < at('HANDLE.set('))
  assert.ok(at('HANDLE.set(') < main.lastIndexOf('allow_capture()'))
  assert.ok(main.lastIndexOf('allow_capture()') < at('desktop.run('))
})

test('The microphone is one plain engine that nothing restarts', () => {
  const audio = readFileSync('native/Audio.swift', 'utf8')
  // Echo cancelling engines stop themselves soon after reopening (7 of 8 measured).
  assert.ok(!audio.includes('setVoiceProcessingEnabled'))
  assert.ok(audio.includes('AVAudioEngineConfigurationChange'))
})
