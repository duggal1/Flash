/** Replay observed decisions on fresh disposable state. Never invoke a planner. */
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { z } from 'zod'
import { decision } from '../../review/decision.js'
import { cases, trial } from './trials.js'
import { measure } from './driver.js'

const turn = z.object({
  request: z.string(),
  model: z.literal('gpt-6.1-terra'),
  tier: z.enum(['priority', 'fast']),
  effort: z.literal('low'),
  decision: z.unknown().refine((d) => decision.safeParse(d).success),
})
const identity = z.object({
  mode: z.enum(['warm', 'cold']),
  id: z.string().refine((id) => cases.includes(id)),
  seed: z.number().int().min(0).max(4),
})
const record = identity.extend({ turns: z.array(turn).min(1).max(2) })
const dir = process.argv[2]
if (!dir) throw Error('Provide the out directory from a completed Terra text run.')
const schedule = z.array(identity).parse(JSON.parse(readFileSync(join(dir, 'schedule.json'), 'utf8')))
const entries = readFileSync(join(dir, 'observations.jsonl'), 'utf8')
  .trim()
  .split('\n')
  .map((line) => record.parse(JSON.parse(line)))
assert.deepEqual(
  entries.map((row) => identity.parse(row)),
  schedule,
)
assert.equal(new Set(schedule.map((item) => JSON.stringify(item))).size, schedule.length)
let passed = 0
let consumed = 0
async function replay(mode: 'warm' | 'cold') {
  for (const item of entries.filter((e) => e.mode === mode)) {
    let index = 0
    const next = (request: string) => {
      const observed = item.turns[index++]
      assert.ok(observed, 'Missing recorded decision')
      assert.equal(request, observed.request, 'Request changed after recording')
      consumed++
      return observed.decision
    }
    try {
      await trial(item.id, item.seed, 'control', measure(), next)
      assert.equal(index, item.turns.length, 'Unused recorded decision')
      passed++
    } catch (error) {
      console.error(item.mode, item.id, item.seed, error)
      process.exitCode = 1
    }
  }
}
await Promise.all([replay('warm'), replay('cold')])
console.log(
  passed + '/' + entries.length,
  'scenarios with',
  consumed,
  'recorded decisions. No new model calls.',
)
