import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
const read = name => readFileSync(new URL('../docs/results/acceptance/'+name+'.jsonl',import.meta.url),'utf8')
  .trim().split('\n').map(s=>JSON.parse(s)).filter(r=>r.stage==='asr')
const normalize=s=>s.toLowerCase().match(/[a-z0-9']+/g)?.join(' ') ?? ''
const [baseline,candidate]=process.argv.slice(2).map(read)
assert.equal(baseline.length,8)
assert.deepEqual(candidate.map(r=>[r.id,r.expected]),baseline.map(r=>[r.id,r.expected]))
const lost=[],gained=[]
for(const [i,row] of baseline.entries()){
  const exact=normalize(row.expected)===normalize(row.text)
  const now=normalize(row.expected)===normalize(candidate[i].text)
  if(exact && !now)lost.push({id:row.id,expected:row.expected,actual:candidate[i].text})
  if(!exact && now)gained.push(row.id)
}
console.log(JSON.stringify({lost,gained}))
assert.deepEqual(lost,[])
