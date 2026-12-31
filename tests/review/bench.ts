import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { z } from 'zod'
import { cases, trial } from './trials.js'
import { measure } from './driver.js'

const [, , output, requested = 'warm,cold', count = '5', selected] = process.argv
if (!output) throw Error('bench EMPTY_OUTPUT_DIR warm,cold 5 [R02,R04]')
const modes = z
  .array(z.enum(['warm', 'cold', 'control']))
  .min(1)
  .parse(requested?.split(','))
const seeds = z.coerce.number().int().max(50).min(1).parse(count)
const ids = selected?.split(',') ?? cases
if (new Set(modes).size !== modes.length) throw Error('Duplicate condition')
if (!ids.every((i) => cases.includes(i)) || new Set(ids).size !== ids.length)
  throw Error('Invalid trial IDs')
if (
  modes.some((m) => m !== 'control') &&
  (!process.env.FLASH_SHELL || process.env.FLASH_REX !== '/usr/bin/false')
)
  throw Error('Set FLASH_SHELL to tests/cases/shell and disable Rex.')
const pace = Number(process.env.FLASH_CASE_INTERVAL_MS ?? 2850)
if (!Number.isFinite(pace) || pace < 0) throw Error('Invalid pacing interval.')
let state = 602812
const schedule = modes.flatMap((mode) =>
  Array.from({ length: seeds }, (_, seed) => ids.map((id) => ({ mode, id, seed }))).flat(),
)
for (let n = schedule.length - 1; n > 0; n--) {
  state = (1664525 * state + 1013904223) >>> 0
  const j = state % (n + 1)
  const a = schedule[n],
    b = schedule[j]
  if (a && b) {
    schedule[n] = b
    schedule[j] = a
  }
}
mkdirSync(output, { mode: 0o700 })
writeFileSync(join(output, 'schedule.json'), JSON.stringify(schedule), { mode: 0o600 })
let passed = 0
for (const slot of schedule) {
  const stats = measure()
  const started = performance.now()
  let error = ''
  try {
    await trial(slot.id, slot.seed, slot.mode, stats)
    passed++
  } catch (e) {
    error = String(e).slice(0, 360)
  }
  const ms = Math.round(performance.now() - started)
  const record = { ...slot, pass: !error, error, ms, ...stats }
  appendFileSync(join(output, 'observations.jsonl'), JSON.stringify(record) + '\n', { mode: 0o600 })
  console.log(slot.mode, slot.id, slot.seed, ms, error ? error.split('\n')[0] : 'ok')
  if (error && /usage limit|quota exceeded|rate limit/i.test(error)) {
    console.error('Stopping because the provider reported a limit.')
    break
  }
  const calls = stats.turns.length + (slot.mode === 'warm' ? stats.startup.length : 0)
  if (slot.mode !== 'control') await delay(Math.max(0, calls * pace - ms))
}
console.log(passed + '/' + schedule.length)
if (passed !== schedule.length) process.exitCode = 1
