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
test('Settings are exactly three tabs and never scroll', () => {
  const ui = readFileSync('ui/main.tsx', 'utf8')
  const css = readFileSync('ui/style.css', 'utf8')
  assert.match(ui, /role="tablist"/)
  assert.deepEqual([...ui.matchAll(/\{ id: '(\w+)', name: '(General|Voice|Permissions)' \}/g)].map(m => m[2]), ['General', 'Voice', 'Permissions'])
  assert.doesNotMatch(ui, /settings-scroll|<nav|Recent|Haiku|Sonnet|Opus/)
  assert.doesNotMatch(css, /settings-scroll/)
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
test('Only Nemotron 3.5 ASR Streaming 0.6B and Phonon are pinned by version and digest', () => {
  const files = JSON.parse(readFileSync('engine/models.json', 'utf8'))
  assert.equal(files.filter(f => f.role === 'speak').length, 8)
  const listen = files.filter(f => f.role === 'listen')
  assert.equal(listen.length, 1)
  assert.match(listen[0].url, /^https:\/\/huggingface\.co\/nvidia\/nemotron-3\.5-asr-streaming-0\.6b\/resolve\/[0-9a-f]{40}\/nemotron-3\.5-asr-streaming-0\.6b\.q8_0\.gguf$/)
  assert.equal(new Set(files.map(f => f.url)).size, files.length)
  for (const f of files) {
    assert.match(f.url, /^https:\/\/huggingface\.co\/[\w.-]+\/[\w.-]+\/resolve\/[0-9a-f]{40}\/(?:voices\/)?[\w.-]+$/)
    assert.match(f.sha256, /^[0-9a-f]{64}$/)
  }
  for (const file of ['engine/build.rs', 'scripts/mac.sh', 'engine/src/voice.rs', 'engine/src/recognition.rs'])
    assert.doesNotMatch(readFileSync(file, 'utf8'), /moonshine/i, file)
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

test('The microphone is one voice-processing unit without raw capture, and only the microphone', () => {
  const audio = readFileSync('native/Audio.swift', 'utf8')
  const bridge = readFileSync('native/Bridge.swift', 'utf8')
  // AVAudioEngine voice processing fails to initialise on this Mac (-10875). The raw unit works.
  assert.ok(audio.includes('kAudioUnitSubType_VoiceProcessingIO'))
  assert.ok(!audio.includes('setVoiceProcessingEnabled'))
  // Flash's speech leaves through the same unit, so it is the echo reference.
  assert.ok(audio.includes('kAudioUnitProperty_SetRenderCallback') && audio.includes('manualRenderingBlock'))
  // Device changes and unexpected stops reopen it. Keep raw capture disabled.
  assert.ok(audio.includes('kAudioHardwarePropertyDefaultInputDevice') && audio.includes('kAudioOutputUnitProperty_IsRunning'))
  assert.ok(!audio.includes('kAudioUnitSubType_HALOutput'))
  assert.ok(audio.includes('Voice processing failed. Microphone capture is off.'))
  // The Mac's own sound is opt-in: nothing starts the tap at launch.
  assert.doesNotMatch(bridge, /room\.start\(\) \}/)
  assert.match(bridge, /case "room":/)
})
