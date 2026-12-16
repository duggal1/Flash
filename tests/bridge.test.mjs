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

test('glass and control rendering do not request native blur or SwiftUI', () => {
  const panel = ['Display', 'FloatView', 'Glass'].map(name => readFileSync(`native/${name}.swift`, 'utf8')).join('\n')
  const settings = readFileSync('src-tauri/tauri.conf.json','utf8')
  assert.equal(/SwiftUI|NSVisualEffectView|NSHostingView|CIGaussianBlur/.test(panel), false)
  assert.equal(settings.includes('windowEffects'),false)
})
