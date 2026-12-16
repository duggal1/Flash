import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import '@fontsource-variable/instrument-sans/index.css'
import './style.css'
import { Words } from './Words'

const native = isTauri()
// Settings with no control in the window stay fixed.
const fixed = { color: '#fa428d', motion: 1, model: 'haiku', personality: 'Be concise, curious and direct.' }
const defaults = { male: false, sensitivity: 70, spoken: true, autostart: true }
type Prefs = typeof defaults
type Access = { mic: boolean; access: boolean }
type Hearing = { ready?: boolean; downloading?: boolean; done?: number; total?: number; error?: string }

const read = (key: string) => {
  try {
    return JSON.parse(localStorage.getItem(key) || 'null')
  } catch {
    return null
  }
}
function load(): Prefs {
  const saved = read('flash.voice') ?? {}
  return Object.fromEntries(Object.entries(defaults).map(([k, v]) => [k, typeof saved[k] === typeof v ? saved[k] : v])) as Prefs
}
const action = <T,>(name: string) => invoke<T>('setup_action', { name })
const preview = new URLSearchParams(native ? '' : location.search)

function App() {
  const [prefs, setPrefs] = useState(load)
  const [step, setStep] = useState(native ? (read('flash.ready') ? -1 : 0) : Number(preview.get('step') ?? -1))
  const [access, setAccess] = useState<Access>({ mic: preview.has('allowed'), access: preview.has('allowed') })
  const [hearing, setHearing] = useState<Hearing>(preview.has('loading') ? { downloading: true, done: 43, total: 100 } : { ready: !native })
  const [visible, setVisible] = useState(!native)
  const [mic, setMic] = useState(preview.has('allowed'))
  const [heard, setHeard] = useState(false)
  const [project, setProject] = useState('')
  const [error, setError] = useState('')
  const first = useRef(true)
  const setup = step >= 0
  const set = (p: Partial<Prefs>) => setPrefs((v) => ({ ...v, ...p }))
  const fail = (e: unknown) => setError(String(e))
  function go<T>(work: () => Promise<T>, done?: (r: T) => void) {
    setError('')
    if (native) work().then(done).catch(fail)
  }

  useEffect(() => {
    if (!native) return
    const off: (() => void)[] = []
    async function init() {
      off.push(
        await listen<{ id: number; kind: string; value: unknown }>('flash', ({ payload: { id, kind, value } }) => {
          if (kind === 'begin') setHeard(true)
          else if (kind === 'listen') setHearing(value as Hearing)
          else if (kind === 'mic') setMic(!!value)
          else if (kind === 'voice_setting' && value && typeof value === 'object') {
            if ('spoken' in value && typeof value.spoken === 'boolean') set({ spoken: value.spoken })
            if ('male' in value && typeof value.male === 'boolean') set({ male: value.male })
            if ('sensitivity' in value && typeof value.sensitivity === 'number' && Number.isInteger(value.sensitivity) && value.sensitivity >= 0 && value.sensitivity <= 100) {
              set({ sensitivity: value.sensitivity })
            }
          }
          else if (kind === 'project') setProject(String(value))
          else if (kind === 'error' && !id) setError(String(value))
        }),
        await listen<boolean>('visibility', (e) => setVisible(e.payload)),
      )
      await invoke('settings', { ...fixed, ...prefs })
      setAccess(await invoke<Access>('boot', { model: fixed.model }))
      if (setup) {
        await getCurrentWindow().show()
        await getCurrentWindow().setFocus()
        setVisible(true)
      }
    }
    init().catch(fail)
    return () => off.forEach((f) => f())
  }, [])

  useEffect(() => {
    if (first.current) return void (first.current = false)
    localStorage.setItem('flash.voice', JSON.stringify(prefs))
    const id = setTimeout(() => go(() => invoke('settings', { ...fixed, ...prefs })), 130)
    return () => clearTimeout(id)
  }, [prefs])

  useEffect(() => {
    if (!native || !visible) return
    const refresh = () => action<Access>('permissions').then(setAccess).catch(fail)
    refresh()
    const id = setInterval(refresh, setup ? 700 : 2200)
    return () => clearInterval(id)
  }, [visible, setup])

  // A screen moves on by itself the moment macOS says yes.
  useEffect(() => {
    if (!((step === 1 && access.mic) || (step === 2 && access.access))) return
    const id = setTimeout(() => setStep(step + 1), 800)
    return () => clearTimeout(id)
  }, [step, access.mic, access.access])

  if (setup) {
    const share = hearing.downloading && hearing.total ? ` ${Math.floor(((hearing.done ?? 0) / hearing.total) * 100)}%` : ''
    const listenNow = () => go(() => invoke('microphone', { on: true }))
    const next = () => setStep(step + 1)
    const finish = () => {
      localStorage.setItem('flash.ready', 'true')
      setError('')
      setStep(-1)
      go(() => action('close'))
    }
    const [head, line, label, act, skip] = [
      ['Talk to your Mac', 'Say what you want done. It happens.', 'Continue', next],
      access.mic
        ? ['Microphone on', 'Your voice is turned into text on this Mac.']
        : ['Turn on the microphone', 'Your voice is turned into text on this Mac.', 'Allow', listenNow, next],
      access.access
        ? ['App control on', 'You can change this in System Settings.']
        : ['Allow app control', 'System Settings opens. Drag the card beside it into the list.', 'Open Settings', () => go(() => action('access')), next],
      heard
        ? ['You’re set', 'Just talk. Answers open under the pill.', 'Done', finish]
        : mic
          ? ['Say “Open Safari”', 'It’s listening.', '', undefined, finish]
          : ['Say “Open Safari”', 'Turn the microphone on first.', 'Turn On', listenNow, finish],
    ][step] as [string, string, string?, (() => void)?, (() => void)?]
    const waiting = act === listenNow && !hearing.ready
    const fill = { '--fill': hearing.total ? 0.15 + (0.75 * (hearing.done ?? 0)) / hearing.total : 0.4 } as React.CSSProperties
    return (
      <main className="glass setup">
        <div className="drop" aria-hidden="true">
          {waiting && <><i className="tide" style={fill} /><i className="tide" style={fill} /></>}
          {step === 2 ? <span className="switch" role="presentation" aria-checked={access.access} /> : <img src="/logo.svg" alt="" />}
        </div>
        <Words as="h1" text={head} />
        <Words text={line} />
        <div className="acts">
          {label && (
            <button className="btn main" disabled={waiting} onClick={act}>
              {waiting ? `Getting ready${share}` : label}
            </button>
          )}
          {skip && <button className="btn bare" onClick={skip}>Skip</button>}
        </div>
        <div className="fault" role="alert">{error || (waiting && hearing.error)}</div>
      </main>
    )
  }

  const toggle = (label: string, on: boolean, change: () => void) => (
    <div className="row">
      <span>{label}</span>
      <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={change} />
    </div>
  )
  const permission = (label: string, on: boolean, name: string) => (
    <div className="row">
      <span>{label}</span>
      {on ? <small>Allowed</small> : <button className="btn" onClick={() => go(() => action(name))}>Allow</button>}
    </div>
  )
  const point = (e: React.PointerEvent) => {
    const box = e.currentTarget.getBoundingClientRect()
    set({ sensitivity: Math.round(Math.min(1, Math.max(0, (e.clientX - box.left - 10) / (box.width - 20))) * 100) })
  }
  return (
    <main className="glass">
      <div className="pane">
        {toggle('Listen on launch', prefs.autostart, () => set({ autostart: !prefs.autostart }))}
        {toggle('Speak replies', prefs.spoken, () => set({ spoken: !prefs.spoken }))}
        <div className="row">
          <span>Voice</span>
          <div
            className="seg"
            role="radiogroup"
            aria-label="Voice"
            style={{ '--at': prefs.male ? 1 : 0 } as React.CSSProperties}
            onKeyDown={(e) => {
              if (!e.key.startsWith('Arrow')) return
              e.preventDefault()
              set({ male: !prefs.male })
              e.currentTarget.querySelectorAll('button')[prefs.male ? 0 : 1].focus()
            }}
          >
            <i aria-hidden="true" />
            {['Female', 'Male'].map((name, i) => (
              <button key={name} role="radio" aria-checked={prefs.male === !!i} tabIndex={prefs.male === !!i ? 0 : -1} onClick={() => set({ male: !!i })}>{name}</button>
            ))}
          </div>
        </div>
        <div className="row">
          <span>Sensitivity</span>
          <div
            className="slider"
            role="slider"
            tabIndex={0}
            aria-label="Microphone sensitivity"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={prefs.sensitivity}
            style={{ '--p': prefs.sensitivity / 100 } as React.CSSProperties}
            onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), point(e))}
            onPointerMove={(e) => e.currentTarget.hasPointerCapture(e.pointerId) && point(e)}
            onKeyDown={(e) => {
              const by = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key]
              if (!by) return
              e.preventDefault()
              set({ sensitivity: Math.min(100, Math.max(0, prefs.sensitivity + by * (e.shiftKey ? 10 : 2))) })
            }}
          >
            <i aria-hidden="true" />
          </div>
        </div>
      </div>
      <div className="pane">
        {permission('Microphone', access.mic, 'microphone')}
        {permission('App control', access.access, 'access')}
        <div className="row">
          <span>Code folder</span>
          {project && <small style={{ flex: 1, textAlign: 'right' }}>{project.split('/').pop()}</small>}
          <button className="btn" onClick={() => go(() => invoke<string>('choose'), setProject)}>{project ? 'Change' : 'Choose'}</button>
        </div>
      </div>
      <div className="foot">
        <span className="fault" role="alert">{error}</span>
        <button className="btn bare" onClick={() => go(() => action('quit'))}>Quit</button>
      </div>
    </main>
  )
}
createRoot(document.getElementById('root')!).render(
  <>
    <App />
    <div className="drag" data-tauri-drag-region="" />
  </>,
)
