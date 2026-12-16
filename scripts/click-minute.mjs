// Include cold browser launch, driver process startup, and teardown in wall time.
// Each batch uses a new isolated browser. An interrupted batch fails the test.
import {execFileSync} from 'node:child_process'
import assert from 'node:assert/strict'
const start=performance.now()
let hits=0, minuteHits=0
do {
  const batch=JSON.parse(execFileSync(process.execPath,['tests/click-rate.mjs','500','--frames'],{encoding:'utf8',timeout:45000}))
  assert.equal(batch.attempts,500)
  assert.equal(batch.correct,500)
  hits+=batch.correct
  const elapsed=performance.now()-start
  if(elapsed<=60000) minuteHits=hits
  console.log(JSON.stringify({...batch,elapsed}))
} while(performance.now()-start<60000)
const elapsed=performance.now()-start
console.log(JSON.stringify({hits,elapsed,verified_per_minute:hits*60000/elapsed,completed_in_first_minute_at_least:minuteHits}))
assert(minuteHits>=1000)
