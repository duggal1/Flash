// A pretend Mac whose screen is a real, hidden Chrome. Answers the engine's native calls over stdio, one JSON a line.
// Sites the tests may change are local copies (sites.html), so nothing is ever posted or bought for real.
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { createInterface } from 'node:readline'
const dir = mkdtempSync(tmpdir() + '/flash-web-'), site = readFileSync(new URL('./sites.html', import.meta.url), 'utf8')
const workspace = readFileSync(new URL('../horizon/workspace.html', import.meta.url), 'utf8')
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`,
  '--no-first-run', '--mute-audio', '--disable-background-timer-throttling', '--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', '--window-size=1280,800', '--disable-features=Translate', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
// However this ends, its Chrome and profile go with it.
let over = false
const leave = () => { if (over) return; over = true; chrome.once('exit', () => { try { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 }) } catch {} process.exit(0) }); chrome.kill(); setTimeout(() => chrome.kill('SIGKILL'), 2000) }
for (const s of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.on(s, leave)
for (const s of ['uncaughtException', 'unhandledRejection']) process.on(s, error => { console.error(error); leave() })
chrome.on('exit', (code, signal) => {
  if (!over) {
    console.error('Test Chrome closed unexpectedly', code, signal)
    rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 })
    process.exit(1)
  }
})
setTimeout(leave, 15 * 60_000)
const url = await new Promise(ok => { let t = ''; chrome.stderr.on('data', d => { t += d; const m = t.match(/ws:\/\/\S+/); if (m) ok(m[0]) }) })
const ws = new WebSocket(url); await new Promise(ok => ws.onopen = ok)
let n = 0; const waiting = new Map(), sleep = ms => new Promise(ok => setTimeout(ok, ms))
const cdp = (method, params = {}, sessionId) => new Promise((ok, no) => { waiting.set(++n, [ok, no]); ws.send(JSON.stringify({ id: n, method, params, sessionId })) })
ws.onmessage = ({ data }) => { const m = JSON.parse(data)
  if (m.id) { const [ok, no] = waiting.get(m.id) ?? []; waiting.delete(m.id); m.error ? no?.(Error(m.error.message)) : ok?.(m.result) }
  else if (m.method === 'Fetch.requestPaused') { const { requestId, request, resourceType } = m.params, host = new URL(request.url).hostname
    if (resourceType === 'Document' && host === 'workspace.test') {
      cdp('Fetch.fulfillRequest', { requestId, responseCode: 200, responseHeaders: [{name:'content-type',value:'text/html; charset=utf-8'}], body:Buffer.from(workspace).toString('base64') }, m.sessionId).catch(() => {})
    } else if (resourceType === 'Document' && /(^|\.)((x|twitter|youtube|amazon|google|chess|mail\.google|websudoku|superwhisper)\.com|murmr\.app|fazm\.ai)$/.test(host)) setTimeout(() => cdp('Fetch.fulfillRequest', { requestId, responseCode: 200,
      responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body: Buffer.from(site).toString('base64') }, m.sessionId).catch(() => {}), 250)
    else cdp('Fetch.failRequest', { requestId, errorReason: 'Failed' }, m.sessionId).catch(() => {}) } }
// Windows: each is a page of its own. The last in `stack` is in front.
const wins = new Map(); let stack = [], made = 100, keys = new Map(), k = 0, tick = 1, app = 'Google Chrome', held = 0, mouse = [640, 400]
const front = () => wins.get(stack.at(-1))
// The browser's tabs, in the file the pretend shell lists and closes them from. A new address is a new tab, as on a real Mac.
const FILE = process.env.FLASH_SHELL_HOME + '/.tabs', tabs = () => existsSync(FILE) ? readFileSync(FILE, 'utf8').split('\n').filter(Boolean).map(l => l.split('\t')) : [], keep = rows => writeFileSync(FILE, rows.map(r => r.join('\t')).join('\n') + '\n')
let serial = 500
function opened(address, w, { mine, there }) { const rows = tabs(), id = mine || there || String(++serial), at = rows.find(r => r[6] == id), title = new URL(address).hostname
  if (at) { at[3] = title; at[4] = address } else rows.push(['Google Chrome', String([...new Set(rows.map(r => r[5])), String(w)].indexOf(String(w)) + 1), String(rows.filter(r => r[5] == w).length + 1), title, address, String(w), id]); keep(rows); return id }
async function window_(address) {
  const { targetId } = await cdp('Target.createTarget', { url: 'about:blank', width: 1280, height: 800, newWindow: true })
  const { sessionId } = await cdp('Target.attachToTarget', { targetId, flatten: true }), id = ++made
  await cdp('Fetch.enable', { patterns: [{ urlPattern: 'http*' }] }, sessionId); await cdp('Page.enable', {}, sessionId); await cdp('Runtime.enable', {}, sessionId)
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false }, sessionId)
  await cdp('Emulation.setFocusEmulationEnabled', { enabled: true }, sessionId)
  wins.set(id, { id, targetId, sessionId }); stack.push(id); if (address) await go(wins.get(id), address); return wins.get(id)
}
const js = async (w, code) => (await cdp('Runtime.evaluate', { expression: code, returnByValue: true, awaitPromise: true }, w.sessionId)).result?.value
// What each site wrote down, kept when the tab goes on to another site.
const wrote = new Map, NOTES = '[location.hostname.replace("www.",""),JSON.parse(localStorage.log||"[]")]'
const jot = async w => { const v = await js(w, NOTES).catch(() => null); if (v) wrote.set(v[0], v[1]) }
async function go(w, address) { await jot(w); await cdp('Page.navigate', { url: address }, w.sessionId); for (let i = 0; i < 40 && !(await js(w, 'document.readyState=="complete"&&document.title').catch(() => 0)); i++) await sleep(50) }
// Like the Accessibility reader: what is in view, breadth first, with a name and its middle.
const READ = `(()=>{const R=[],seen=new Set;window.__k??=new Map;let q=[document.body],n=0;const T=e=>(e.innerText||'').trim().replace(/\\s+/g,' ');
while(q.length&&R.length<220&&n++<4000){const e=q.shift();if(!e||e.nodeType!=1)continue;const s=getComputedStyle(e);if(s.display=='none'||s.visibility=='hidden')continue;q.push(...e.children);
const b=e.getBoundingClientRect(),x=Math.round(b.x+b.width/2),y=Math.round(b.y+b.height/2);if(b.width<3||b.height<3||x<0||y<0||x>1280||y>800)continue;
const t=e.tagName,r=e.getAttribute('role')||'',l=e.getAttribute('aria-label')||'';let k='',f=0;
if(t=='INPUT'&&e.type=='checkbox'||r=='checkbox')k='checkbox';else if(/^(INPUT|TEXTAREA)$/.test(t)&&e.type!='submit'||e.isContentEditable&&!e.parentElement.isContentEditable)k='field',f=1;
else if(t=='BUTTON'||r=='button')k='button';else if(t=='A')k='link';else if(/^H[1-4]$/.test(t))k='heading';else if(t=='IMG')k='image';else if(!e.children.length&&T(e)&&!e.closest('[contenteditable]'))k='text';if(!k)continue;
let name=l||e.placeholder||e.dataset.placeholder||e.alt||(f?'':T(e));if(!name&&!f)continue;const off=e.disabled||e.getAttribute('aria-disabled')=='true',v=f?(e.value??T(e)):'';
const id='e'+(window.__n=(window.__n||0)+1);R.push({k,f,name:name.slice(0,400),off,v,x,y,id,c:k=='checkbox'?e.getAttribute('aria-checked')=='true':null});window.__k.set(id,e)}return {title:document.title,R}})()`
async function read(w) {
  const { title, R } = await js(w, READ) ?? { title: '', R: [] }, role = { button: 'AXButton', link: 'AXLink', field: 'AXTextArea', checkbox: 'AXCheckBox' }, items = [], controls = [], listed = new Set
  for (const r of R) { let words = r.f ? `${r.name.slice(0, 60)} = "${r.v.length > 110 ? r.v.slice(0, 40) + ' … ' + r.v.slice(-64) : r.v}"` : r.name.slice(0, 90)
    if (r.c !== null) words += r.c ? ' (checked)' : ' (unchecked)'; if (r.off) words += ' (off)'
    const line = `${r.k} "${words}" ${r.x} ${r.y}`; if (!listed.has(line)) { listed.add(line); items.push(line) }
    if (role[r.k] && !r.off) { const key = 'k' + ++k; keys.set(key, [w.id, r.id]); controls.push({ app, key, x: r.x, y: r.y, role: role[r.k], label: r.name, field: !!r.f }) } }
  const menu = await js(w, '!!document.querySelector("[role=menu]")')
  if (menu) items.unshift("A menu is open. Press one of its items, or key esc closes it:")
  return { app, menu, title: title + ' - Google Chrome', time: 'Sat 19 Dec 01:30', pointer: mouse, pid: 7, window: w.id, motion: { major: 0, tick }, live: true, complete: true, items, controls }
}
const button = (w, type, x, y, extra = {}) => cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', ...extra }, w.sessionId)
async function click(w, x, y, count = 1, which = 'left') { mouse = [x, y]; await button(w, 'mouseMoved', x, y, { button: 'none' }); for (const type of ['mousePressed', 'mouseReleased']) await button(w, type, x, y, { button: which, clickCount: count }) }
async function key(w, combo) { const parts = combo.toLowerCase().replace('command', 'cmd').split('+'), name = parts.pop(), mods = parts.includes('cmd') ? 4 : parts.includes('shift') ? 8 : 0
  if (mods == 4 && 'nt'.includes(name)) { await window_('https://www.google.com/'); return } if (mods == 4 && name == 'w') { if (stack.length > 1) stack.pop()
    if (parts.includes('shift') || parts.includes('option')) tabsLeft = 0
    else tabsLeft = Math.max(0,tabsLeft-1)
    return } if (mods == 4 && name == 'r') return void await cdp('Page.reload', {}, w.sessionId)
  // Paste: what the pretend Mac's clipboard holds (tests/cases/shell writes it) lands where the cursor is.
  if (mods == 4 && name == 'v') { const f = process.env.FLASH_SHELL_HOME + '/.clipboard'; if (existsSync(f)) await cdp('Input.insertText', { text: ` [attached ${readFileSync(f, 'utf8').split('/').pop()}] ` }, w.sessionId); return }
  if (mods == 4 && name == 'a') return void await js(w, `(()=>{const e=document.activeElement;e.select?e.select():getSelection().selectAllChildren(e)})()`)
  const K = { return: ['Enter', 13, '\r'], enter: ['Enter', 13, '\r'], esc: ['Escape', 27], escape: ['Escape', 27], tab: ['Tab', 9], space: [' ', 32, ' '], pagedown: ['PageDown', 34], pageup: ['PageUp', 33], end: ['End', 35], home: ['Home', 36], down: ['ArrowDown', 40], up: ['ArrowUp', 38], left: ['ArrowLeft', 37], right: ['ArrowRight', 39], delete: ['Backspace', 8], backspace: ['Backspace', 8] }[name] ?? [name, name.toUpperCase().charCodeAt(0), mods ? undefined : name]
  for (const type of ['keyDown', 'keyUp']) await cdp('Input.dispatchKeyEvent', { type, key: K[0], code: K[0], windowsVirtualKeyCode: K[1], modifiers: mods, text: type == 'keyDown' ? K[2] : undefined }, w.sessionId) }
async function act(c) { const w = front(), [x, y, dy] = c.at ?? []; tick++
  if (c.expected && c.expected[1] !== w?.id) throw Error('The screen changed. Read again.')
  switch (c.verb) {
    case 'open': { if (!/[.:]/.test(c.text) || / /.test(c.text)) { if (/^chess(\.app)?$/i.test(c.text)) { await window_('https://www.chess.com/play/app'); return { note: 'Chess is in front', pid: 7, window: front().id } }
        if (/chrome/i.test(c.text)) return { note: 'Google Chrome is in front', pid: 7, window: w.id }; throw Error(`no app called ${c.text} is installed. Use the website that does the same, open its address now`) }
      const address = /^https?:/.test(c.text) ? c.text : 'https://' + c.text; const same = !c.fresh && !c.add && !c.mine && tabs().find(r => r[4].replace(/\/$/, '') == address.replace(/\/$/, '')), mine = c.mine && tabs().some(r => r[6] == c.mine) ? c.mine : ''
      if (c.fresh || !w) await window_(address); else if (!(same && (await js(w, 'location.href')).replace(/\/$/, '') == address.replace(/\/$/, ''))) await go(w, address)
      const tab = opened(address, front().id, { mine, there: same?.[6] }); return { note: same ? 'it was already open, now in front' : 'Google Chrome is in front', pid: 7, window: front().id, ...(same ? {} : { tab }) } }
    case 'click': await click(w, x, y); break; case 'double': await click(w, x, y, 2); break; case 'right': await click(w, x, y, 1, 'right'); break
    case 'move': mouse = [x, y]; await button(w, 'mouseMoved', x, y, { button: 'none' }); break
    case 'scroll': await button(w, 'mouseWheel', x, y, { deltaX: 0, deltaY: -dy * 40 }); break
    case 'type': for (const part of c.text.split(/(\n|\t)/)) if (part == '\n') await key(w, 'return'); else if (part == '\t') await key(w, 'tab'); else if (part) await cdp('Input.insertText', { text: part }, w.sessionId); break
    case 'key': if (/^(playpause|next|previous|mute|volume|brightness)/.test(c.text)) return { note: 'sent' }; await key(w, c.text); break
    case 'menu': throw Error('there is no such item there. It has: File, Edit, View'); case 'quit': return { note: 'closed' } }
  return { note: '', pid: 7, window: front().id } }
// The scheduler benchmark reads actual DOM receipts. No synthetic success from act().
const grid = () => {
  const board = document.createElement('div')
  board.style.cssText = 'position:fixed;inset:0;display:grid;grid-template-columns:repeat(10,40px);grid-auto-rows:40px'
  for (let i = 0; i < 100; i++) {
    const cell = document.createElement('button')
    cell.style.cssText = 'width:40px;height:40px;padding:0'
    cell.textContent = cell.dataset.cell = String(i)
    board.append(cell)
  }
  document.body.replaceChildren(board)
  window.receipts = []
  document.addEventListener('click', event => {
    window.receipts.push(event.isTrusted ? Number(event.target.dataset.cell) : -1)
    event.target.style.background = event.target.style.background ? '' : 'skyblue'
  }, true)
  return [...board.children].filter((node, i) => document.elementFromPoint(i % 10 * 40 + 20, Math.floor(i / 10) * 40 + 20) === node).length
}
const DO = {
  grid_start: () => js(front(), '(' + grid.toString() + ')()'),
  grid_receipts: () => js(front(), 'window.receipts'),
  read: () => read(front()), read_window: c => wins.has(c.window) ? read(wins.get(c.window)) : null, front_window: () => [7, front().id], front: c => { if (!wins.has(c.window)) throw Error('that window has closed'); stack = stack.filter(i => i != c.window); stack.push(c.window); return { note: '' } },
  look: async c => process.env.FLASH_AX_ONLY ? {} : ({ image: (await cdp('Page.captureScreenshot', { format: 'jpeg', quality: 55 }, front().sessionId)).data, width: 1280, height: 800, hash: String(++held), sequence: held, major: 0, age_ms: 5 }),
  motion: () => ({ major: 0, tick }), reaction: async c => { await sleep(Math.min(c.timeout_ms, 60)); return { changed: true } },
  spot: async c => { const w = front(), at = c.at?.length ? `document.elementFromPoint(${c.at[0]},${c.at[1]})` : 'document.activeElement'
    return await js(w, `(()=>{const e=${at};if(!e)return{};const f=/^(INPUT|TEXTAREA)$/.test(e.tagName)||e.isContentEditable;return{app:'Google Chrome',role:f?'AXTextArea':'AXButton',label:e.getAttribute('aria-label')||e.innerText||''}})()`) ?? {} },
  press: async c => { const [id, e] = keys.get(c.key) ?? []; if (!id) throw Error('Control expired, moved or covered. Read the window again.'); keys.delete(c.key); tick++
    const ok = await js(wins.get(id), `(()=>{const e=window.__k?.get('${e}');if(!e?.isConnected)return 0;if(/^(INPUT|TEXTAREA)$/.test(e.tagName)&&e.type!='checkbox'||e.isContentEditable)e.focus();else e.click();return 1})()`)
    if (!ok) throw Error('Control expired, moved or covered. Read the window again.'); return { note: '' } },
  scroll_here: async c => { const w = front(); tick++; await button(w, 'mouseWheel', 600, 450, { deltaX: 0, deltaY: -c.lines * 40 }); return { sent: true } },
  scroll_slice: async c => { const w = front(); tick++; await button(w, 'mouseWheel', c.at[0], c.at[1], { deltaX: 0, deltaY: -c.pixels }); await sleep((c.seconds ?? 0) * 1000); return { anchor: [600, 300, 0, 0, 1200, 800] } },
  close_windows: async c => { for (const [, id] of c.windows) if (wins.has(id) && wins.size > 1) { await cdp('Target.closeTarget', { targetId: wins.get(id).targetId }).catch(() => {}); wins.delete(id); stack = stack.filter(i => i != id); keep(tabs().filter(r => r[5] != id)) } return { closed: c.windows.length } },
  seek: async c => ({ found: !!await js(front(), `(()=>{const p=s=>(s||'').toLowerCase().split(/[^\\p{L}\\p{N}]+/u).filter(Boolean).join(' '),e=[...document.querySelectorAll('button,a,input,textarea,[role],[contenteditable]')].find(e=>(' '+p(e.getAttribute('aria-label')||e.placeholder||e.innerText)+' ').includes(${JSON.stringify(' ' + c.name + ' ')}));if(!e)return 0;e.scrollIntoView({block:'center'});return 1})()`) }),
  tile: c => { layout = c.windows.map(w => w[1]); return { note: '', moved: [] } }, permissions: () => ({ access: true, screen: true, mic: true }), clock: () => 5400, act, installed: () => false,
  mark: async () => {
    mark = await js(front(), `({top:scrollY, posts:[...document.querySelectorAll('.post a')].filter(e=>{const b=e.parentElement.getBoundingClientRect();return b.bottom>120 && b.top<innerHeight-120}).map(e=>e.pathname.slice(1))})`)
    return true
  },
  state: async () => { const all = []; for (const w of wins.values()) all.push(await js(w, '({url:location.href,title:document.title})')); const saved = await js(front(), 'window.saved')
    const records = await js(front(), 'location.hostname==="workspace.test" ? JSON.parse(localStorage.records||"[]") : []')
    return { scrollStats: await js(front(), 'window.scrollStats ?? null'), records, all, layout, tabsLeft, tabs: tabs().length, savedVisible: !!saved && mark?.posts.includes(saved.handle), resumed: !!saved && mark?.top > 0 && await js(front(), 'scrollY') > saved.top, logs: (await Promise.all([...wins.values()].map(jot)), [...wrote.values()]) } },
  start: async c => { tabsLeft=c.tabs; await go(front(), c.url); await js(front(), 'localStorage.clear()'); wrote.clear(); for (const id of stack.slice(0, -1)) { await cdp('Target.closeTarget', { targetId: wins.get(id).targetId }).catch(() => {}); wins.delete(id) } stack = stack.slice(-1); layout = []
    if (c.workspace) await js(front(), 'load(' + JSON.stringify(c.workspace) + ')')
    else await go(front(), c.url)
    return true } }
let layout = [], mark, tabsLeft
await window_('https://www.google.com/'); console.log('{"ready":true}')
createInterface({ input: process.stdin }).on('line', async line => { const c = JSON.parse(line); let out; try { out = { ok: DO[c.cmd] ? await DO[c.cmd](c) : true } } catch (e) { out = { failure: e.message } } console.log(JSON.stringify({ n: c.n, ...out })) })
  .on('close', leave)
