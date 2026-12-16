// Local isolated renderer only. Never attach to an existing browser or send OS input.
import {spawn} from 'node:child_process'
import {mkdtempSync,rmSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {createInterface} from 'node:readline'
import {once} from 'node:events'
import assert from 'node:assert/strict'

const minute=process.argv.includes('--minute')
const framed=minute || process.argv.includes('--frames')
const profile=mkdtempSync(join(tmpdir(),'flash-grid-'))
const env = {...process.env}
delete env.DYLD_LIBRARY_PATH
const browser=spawn(process.env.CHROMIUM || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  ['--headless=new','--disable-component-update','--disable-default-apps','--disable-background-timer-throttling','--disable-renderer-backgrounding','--no-first-run','--no-default-browser-check','--disable-background-networking','--disable-sync','--disable-extensions','--remote-debugging-pipe','--user-data-dir='+profile,'about:blank'],
  {env,stdio:['ignore','ignore','inherit','pipe','pipe']})
const driver=spawn('engine/target/release/examples/target_driver',[],{stdio:['pipe','pipe','inherit']})
const lines=createInterface({input:driver.stdout})[Symbol.asyncIterator]()
let next=0,sessionId,buffer=''
const waiting=new Map()
browser.on('exit',(code,signal)=>{for(const req of waiting.values()) req.reject(Error('Browser exited '+(code ?? signal)))})
browser.stdio[4].setEncoding('utf8').on('data',chunk=>{
  const parts=(buffer+chunk).split('\0')
  buffer=parts.pop()
  for(const part of parts){
    const msg=JSON.parse(part), waiter=waiting.get(msg.id)
    if(!waiter) continue
    waiting.delete(msg.id)
    if(msg.error) waiter.reject(Error(msg.error.message))
    else waiter.resolve(msg.result)
  }
})
function call(method,params={}){
  return new Promise((resolve,reject)=>{
    const id=++next
    waiting.set(id,{resolve,reject})
    browser.stdio[3].write(JSON.stringify({method,params,id,sessionId})+'\0')
  })
}
async function evaluate(expression){
  const r=await call('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true})
  assert(!r.exceptionDetails,JSON.stringify(r.exceptionDetails))
  return r.result.value
}
const quantiles=values=>{
  const sorted=values.toSorted((a,b)=>a-b)
  const mean=values.reduce((a,b)=>a+b,0)/values.length
  return {mean,sd:Math.sqrt(values.reduce((a,b)=>a+(b-mean)**2,0)/values.length),
    ...Object.fromEntries([50,95,99].map(p=>['p'+p,sorted[Math.ceil(values.length*p/100)-1]]))}
}
const cutoff=setTimeout(()=>{browser.kill();driver.kill();throw Error('Benchmark stalled')},120000)
try {
  const {targetId}=await call('Target.createTarget',{url:'about:blank'})
  sessionId=(await call('Target.attachToTarget',{targetId,flatten:true})).sessionId
  const version=await call('Browser.getVersion')
  await evaluate(`{
    document.body.style='display:grid;grid-template-columns:repeat(8,78px);gap:5px'
    window.hits=[]
    window.round=0
    window.refresh=()=>{
      window.round++
      const ids=Array.from({length:48},(_,i)=>i+1)
      for(let i=ids.length-1;i>0;--i) {
        const j=crypto.getRandomValues(new Uint32Array(1))[0]%(i+1)
        ;[ids[i],ids[j]]=[ids[j],ids[i]]
      }
      document.body.replaceChildren(...ids.map(id=>{
        const b=document.createElement('button')
        b.textContent='Slot '+id
        b.style.height='42px'
        b.addEventListener('click',event=>{
          hits.push({id,round:window.round,trusted:event.isTrusted})
          refresh()
        })
        return b
      }))
    }
    refresh()
  }`)
  const count=Number(process.argv[2] || 1000)
  assert(Number.isInteger(count) && count>0)
  const latency=[],decision=[],render=[],start=performance.now()
  let correct=0,prior=0,withinMinute=0
  for(let step=1;minute ? performance.now()-start < 60000 : step<=count;step++){
    const t=performance.now()
    const grid=await evaluate(`({round:window.round,items:[...document.querySelectorAll('button')].map((b,i)=>{
      const r=b.getBoundingClientRect()
      return {id:i+1,role:'AXButton',label:b.textContent,x:r.x+r.width/2,y:r.y+r.height/2}
    })})`)
    assert.equal(grid.round,step)
    const wanted=1+((step*17)%48)
    const targets=grid.items.map(({id,role,label})=>({id,role,label}))
    const ticket=String(grid.round)
    const d=performance.now()
    driver.stdin.write(JSON.stringify({label:'Slot '+wanted,scene:{ticket,targets,complete:true}})+'\n')
    const response=JSON.parse((await lines.next()).value)
    assert.equal(response.ticket,ticket)
    assert.equal(response.action.op,'press')
    const {x,y}=grid.items[response.action.id-1]
    const a=performance.now()
    // Preserve FIFO event order on a single pipe. Wait for all acknowledgments
    // and the new DOM before obtaining the next target.
    await Promise.all(['mouseMoved','mousePressed','mouseReleased'].map(type=>
      call('Input.dispatchMouseEvent',{type,x,y,button:type==='mouseMoved'?'none':'left',clickCount:type==='mouseMoved'?0:1})))
    if(framed) await evaluate('new Promise(resolve=>requestAnimationFrame(()=>resolve(true)))')
    const got=await evaluate('({hit:hits.at(-1),n:hits.length,after:window.round})')
    if(got.hit?.id===wanted && got.hit.round===step && got.hit.trusted && got.n===step && got.after===step+1) correct++
    else throw Error(JSON.stringify({step,wanted,got,prior}))
    driver.stdin.write(JSON.stringify({verified:true,ticket})+'\n')
    assert.equal(JSON.parse((await lines.next()).value).finished,ticket)
    if(step%100===0)console.error('verified',step,'elapsed',performance.now()-start)
    prior=wanted
    const end=performance.now()
    if(end-start<=60000)withinMinute=correct
    latency.push(end-t); decision.push(a-d); render.push(end-a)
  }
  const ms=performance.now()-start
  console.log(JSON.stringify({browser:version.product,framed,attempts:latency.length,correct,errors:latency.length-correct,ms,withinMinute,verified_per_minute:correct*60000/ms,round_ms:quantiles(latency),rust_ipc_ms:quantiles(decision),mouse_and_verify_ms:quantiles(render)}))
  assert.equal(correct,latency.length)
  if(minute)assert(withinMinute>=1000)
  if(!minute)assert.equal(correct,count)
  assert(correct*60000/ms>=1000)
} finally {
  clearTimeout(cutoff)
  driver.stdin.end()
  if(browser.exitCode===null && !browser.signalCode){const closed=once(browser,'exit');browser.kill();await closed}
  rmSync(profile,{recursive:true,force:true,maxRetries:3})
}
