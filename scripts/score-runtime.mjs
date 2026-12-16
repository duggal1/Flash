import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
const read = name=> readFileSync(new URL('../docs/results/acceptance/'+name+'.jsonl',import.meta.url),'utf8').trim().split('\n').map(s=>JSON.parse(s))
const words = s=>s.toLowerCase().match(/[a-z0-9']+/g) ?? []
function distance(a,b){
  let row=Array.from({length:b.length+1},(_,i)=>i)
  for(const x of a) {
    const next=[row[0]+1]
    for(let i=0;i<b.length;i++)next.push(Math.min(next.at(-1)+1,row[i+1]+1,row[i]+(x===b[i]?0:1)))
    row=next
  }
  return row.at(-1)
}
function stats(values){
  const n=values.length
  const sorted=values.toSorted((a,b)=>a-b)
  const avg=values.reduce((a,b)=>a+b,0)/n
  const sd=Math.sqrt(values.reduce((s,x)=>s+(x-avg)**2,0)/n)
  return {n,sd,...Object.fromEntries([50,95,99].map(p=>['p'+p,sorted[Math.ceil(n*p/100)-1]]))}
}
const ref=read('quiet-1').filter(x=>x.stage==='asr')
assert.equal(ref.length,8)
for(const name of process.argv.slice(2)){
  const rows=read(name),predictions=rows.filter(x=>x.stage==='asr')
  assert.deepEqual(predictions.map(x=>[x.id,x.expected]),ref.map(x=>[x.id,x.expected]))
  const missed=predictions.filter(x=>!x.text).map(x=>x.id)
  const errors=predictions.map(x=>distance(words(x.expected),words(x.text)))
  const total=errors.reduce((s,n)=>s+n,0),count=ref.reduce((s,x)=>s+words(x.expected).length,0)
  const byId=new Map(ref.map(x=>[x.id,x.audio_ms]))
  const partials=[],finals=[]
  for(const {id,event,ms} of rows) {
    if(!event)continue
    if(event.kind==='partial' && event.value && !partials.some(e=>e.id===id))partials.push({id,ms:ms-400})
    if(event.kind==='transcript')finals.push(ms-400-byId.get(id))
  }
  console.log(JSON.stringify({name,exact:errors.filter(n=>n===0).length,errors:total,words:count,wer:total/count,missed,partial_from_file_start_ms:stats(partials.map(p=>p.ms)),transcript_from_file_end_ms:stats(finals)}))
}
