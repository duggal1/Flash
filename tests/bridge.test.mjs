import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

test('the native pill receives meter events without a WebKit round trip', () => {
  const host = readFileSync('src-tauri/src/main.rs', 'utf8')
    .split('impl Host for Mac {')[1]
    .split('fn native(')[0]
  const pill = readFileSync('native/Display.swift', 'utf8')
  assert.doesNotMatch(host.split('let _ = call(')[0], /v\["kind"\] != "level"/)
  assert.match(host, /"cmd":"event","event":v/)
  assert.match(host, /Some\([^)]*"level"[^)]*\)[\s\S]*self\.0\.emit/)
  assert.match(pill, /case "level": if mic/)
})

test('only the hidden settings window uses the native popover effect', () => {
  const panel = ['Display', 'FloatView', 'Glass'].map(name => readFileSync(`native/${name}.swift`, 'utf8')).join('\n')
  const settings = readFileSync('src-tauri/tauri.conf.json','utf8')
  assert.equal(/SwiftUI|NSVisualEffectView|NSHostingView|CIGaussianBlur/.test(panel), false)
  const { windows } = JSON.parse(settings).app
  assert.equal(windows.length, 1)
  assert.equal(windows[0].visible, false)
  assert.equal(windows[0].create, false)
  assert.deepEqual(windows[0].windowEffects, { effects: ['popover'], state: 'active', radius: 34 })
})
