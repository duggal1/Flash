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
const fixed = { motion: 1 }
// How Flash talks. Their own instructions are added after it.
const moods = {
  friendly: { name: 'Friendly', text: 'Warm, upbeat and kind, like a close friend.' },
  flirty: { name: 'Flirty', text: 'Playful and a little flirty, charming and teasing, never crude.' },
  calm: { name: 'Calm', text: 'Calm, gentle and reassuring.' },
  witty: { name: 'Witty', text: 'Quick and dry, with a light joke now and then.' },
  direct: { name: 'Direct', text: 'Brisk and to the point. No small talk.' },
}
type Mood = keyof typeof moods
function mood(value: unknown): Mood {
  return typeof value === 'string' && value in moods ? (value as Mood) : 'friendly'
}
// Each theme is one liquid: a bright edge, the colour itself, and its deep end.
const themes = {
  flash: { name: 'Flash pink', hi: '#ff9cc4', live: '#fa428d', lo: '#c71f68' },
  ember: { name: 'Ember', hi: '#ffb48c', live: '#ff6b2c', lo: '#cc4310' },
  citrine: { name: 'Citrine', hi: '#ffdc7a', live: '#f5ac12', lo: '#b87700' },
  jade: { name: 'Jade', hi: '#86e8c2', live: '#14b884', lo: '#087a57' },
  lagoon: { name: 'Lagoon', hi: '#9cc4ff', live: '#3482ff', lo: '#1750c4' },
  iris: { name: 'Iris', hi: '#c9b6ff', live: '#8b5cf6', lo: '#5a2fcf' },
  graphite: { name: 'Graphite', hi: '#c3c7cf', live: '#6b7280', lo: '#3b4049' },
}
type Theme = keyof typeof themes
function theme(value: unknown): Theme {
  return typeof value === 'string' && value in themes ? (value as Theme) : 'flash'
}
function paint(t: Theme) {
  const style = document.documentElement.style
  for (const key of ['hi', 'live', 'lo'] as const) style.setProperty(`--${key}`, themes[t][key])
}
const defaults = { sensitivity: 70, speed: 100, spoken: true, autostart: true }
type Planner = 'auto' | 'haiku' | 'gpt-6.1-terra'
function planner(value: unknown): Planner {
  return value === 'haiku' || value === 'gpt-6.1-terra' ? value : 'auto'
}
const voices = { zoey: 'Zoey', harper: 'Harper' }
type Voice = keyof typeof voices
function speaker(value: unknown): Voice {
  return value === 'harper' ? 'harper' : 'zoey'
}
type Prefs = typeof defaults & { model: Planner; voice: Voice; theme: Theme; mood: Mood; instructions: string }
type Access = { mic: boolean; access: boolean; screen: boolean; all?: boolean }
type Model = { ready?: boolean; downloading?: boolean; done?: number; total?: number; error?: string }

const read = (key: string) => {
  try {
    return JSON.parse(localStorage.getItem(key) || 'null')
  } catch {
    return null
  }
}
function load(): Prefs {
  const saved: unknown = read('flash.voice')
  if (!saved || typeof saved !== 'object') return { ...defaults, model: 'auto', voice: 'zoey', theme: 'flash', mood: 'friendly', instructions: '' }
  return {
    mood: mood('mood' in saved ? saved.mood : undefined),
    instructions: 'instructions' in saved && typeof saved.instructions === 'string' ? saved.instructions.slice(0, 1500) : '',
    theme: theme('theme' in saved ? saved.theme : undefined),
    model: planner('model' in saved ? saved.model : undefined),
    voice: speaker('voice' in saved ? saved.voice : undefined),
    spoken: 'spoken' in saved && typeof saved.spoken === 'boolean' ? saved.spoken : defaults.spoken,
    autostart: 'autostart' in saved && typeof saved.autostart === 'boolean' ? saved.autostart : defaults.autostart,
    speed: 'speed' in saved && typeof saved.speed === 'number' && saved.speed >= 60 && saved.speed <= 200 ? saved.speed : defaults.speed,
    sensitivity: 'sensitivity' in saved && typeof saved.sensitivity === 'number' &&
      Number.isInteger(saved.sensitivity) && saved.sensitivity >= 0 && saved.sensitivity <= 100
      ? saved.sensitivity : defaults.sensitivity,
  }
}
const sent = ({ theme, mood, instructions, ...prefs }: Prefs) => ({
  ...fixed,
  ...prefs,
  color: themes[theme].live,
  personality: `${moods[mood].text} ${instructions.trim()}`.trim(),
})
const action = <T,>(name: string) => invoke<T>('setup_action', { name })
const preview = new URLSearchParams(native ? '' : location.search)

function App() {
  const [prefs, setPrefs] = useState(() => ({ ...load(), ...(preview.has('theme') && { theme: theme(preview.get('theme')) }) }))
  useEffect(() => paint(prefs.theme), [prefs.theme])
  const [fallback, setFallback] = useState(false)
  const [step, setStep] = useState(native ? (read('flash.ready') ? -1 : 0) : Number(preview.get('step') ?? -1))
  const [access, setAccess] = useState<Access>({ mic: preview.has('allowed'), access: preview.has('allowed'), screen: preview.has('allowed') })
  const [hearing, setHearing] = useState<Model>(preview.has('loading') ? { downloading: true, done: 43, total: 100 } : { ready: !native })
  const [speech, setSpeech] = useState<Model>(preview.has('loading') ? { downloading: true, done: 72, total: 100 } : { ready: !native })
  const [playing, setPlaying] = useState('')
  const [visible, setVisible] = useState(!native)
  const [mic, setMic] = useState(preview.has('allowed'))
  const [history, setHistory] = useState<string[] | null>(null)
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
          else if (kind === 'listen') setHearing(value as Model)
          else if (kind === 'speak') setSpeech(value as Model)
          else if (kind === 'preview') setPlaying(String(value))
          else if (kind === 'mic') setMic(!!value)
          else if (kind === 'voice_setting' && value && typeof value === 'object') {
            if ('autostart' in value && typeof value.autostart === 'boolean') set({ autostart: value.autostart })
            if ('theme' in value) set({ theme: theme(value.theme) })
            if ('mood' in value) set({ mood: mood(value.mood) })
            if ('spoken' in value && typeof value.spoken === 'boolean') set({ spoken: value.spoken })
            if ('voice' in value) set({ voice: speaker(value.voice) })
            if ('speed' in value && typeof value.speed === 'number') set({ speed: value.speed })
            if ('sensitivity' in value && typeof value.sensitivity === 'number' && Number.isInteger(value.sensitivity) && value.sensitivity >= 0 && value.sensitivity <= 100) {
              set({ sensitivity: value.sensitivity })
            }
          }
          else if (kind === 'planner_fallback') setFallback(value === 'gpt-6.1-terra')
          else if (kind === 'project') setProject(String(value))
          else if (kind === 'error' && !id) setError(String(value))
        }),
        await listen<boolean>('visibility', (e) => setVisible(e.payload)),
      )
      await invoke('settings', sent(prefs))
      const allowed = await invoke<Access>('boot')
      setAccess(allowed)
      // Without these two Flash can hear but not see or touch anything, so ask right away.
      if (setup || !allowed.access || !allowed.screen) {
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
    const id = setTimeout(() => go(() => invoke('settings', sent(prefs))), 130)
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
    if (!((step === 1 && access.mic) || (step === 2 && access.access) || (step === 3 && access.screen) || (step === 4 && access.all))) return
    const id = setTimeout(() => setStep(step + 1), 800)
    return () => clearTimeout(id)
  }, [step, access.mic, access.access, access.screen, access.all])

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
        : ['Allow app control', 'Flash clicks and types for you. Turn it on in the list.', 'Open Settings', () => go(() => action('access')), next],
      access.screen
        ? ['Flash can see', 'It looks only while it works on something you asked.']
        : ['Let Flash see the screen', 'It looks only while it works on something you asked. macOS reopens Flash after this.', 'Open Settings', () => go(() => action('screen')), next],
      access.all
        ? ['The whole Mac is yours', 'Apps, files, calendars, contacts, photos and sound.']
        : ['Give Flash the whole Mac', 'Apps, files, calendars, contacts, photos and sound, asked once. Say no to anything you like.', 'Allow All', () => go(() => action('everything')), next],
      heard
        ? ['You’re set', 'Just talk. Answers open under the pill.', 'Done', finish]
        : mic
          ? ['Say “Open Safari”', 'It’s listening.', '', undefined, finish]
          : ['Say “Open Safari”', 'Turn the microphone on first.', 'Turn On', listenNow, finish],
    ][step] as [string, string, string?, (() => void)?, (() => void)?]
    const waiting = act === listenNow && !!hearing.downloading
    const fill = { '--fill': hearing.total ? 0.15 + (0.75 * (hearing.done ?? 0)) / hearing.total : 0.4 } as React.CSSProperties
    return (
      <main className="glass setup">
        <div className="drop" aria-hidden="true">
          {waiting && <><i className="tide" style={fill} /><i className="tide" style={fill} /></>}
          {step >= 2 && step <= 4 ? <span className="switch" role="presentation" aria-checked={[access.access, access.screen, !!access.all][step - 2]} /> : <img src="/logo.svg" alt="" />}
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
  if (history !== null) {
    return (
      <main className="glass">
        <div className="row">
          <span>Last 24 hours</span>
          <button className="btn" onClick={() => setHistory(null)}>Back</button>
        </div>
        <section aria-label="Session history" style={{ overflowY: 'auto', overflowWrap: 'anywhere' }}>
          {history.length === 0 ? <p>No journal entries yet.</p> : history.map((entry, i) => <p key={i}>{entry}</p>)}
        </section>
      </main>
    )
  }
  // Both models arrive in the background. Show them as one download.
  const moving = [speech, hearing].filter((m) => m.downloading && m.total && !m.error)
  const sum = (key: 'done' | 'total') => moving.reduce((n, m) => n + (m[key] ?? 0), 0)
  const loading = moving.length > 0 && {
    done: sum('done'),
    total: sum('total'),
    text: `Downloading ${moving.length > 1 ? 'voice and hearing' : moving[0] === speech ? 'voice' : 'hearing'} · ${Math.floor((sum('done') / sum('total')) * 100)}%`,
  }
  return (
    <main className="glass">
      <div className="pane">
        <label className="row">
          <span>Planner</span>
          <select className="planner" value={prefs.model} onChange={(event) => set({ model: planner(event.currentTarget.value) })}>
            <option value="auto">{fallback ? 'Auto · Codex' : 'Auto · Claude first'}</option>
            <option value="haiku">Claude Code</option>
            <option value="gpt-6.1-terra">Codex · 6.1 Terra</option>
          </select>
        </label>
        <div className="row">
          <label htmlFor="theme">Theme</label>
          <div className="pick">
            <i className="swatch" aria-hidden="true" />
            <select id="theme" className="planner" value={prefs.theme} onChange={(event) => set({ theme: theme(event.currentTarget.value) })}>
              {Object.entries(themes).map(([id, t]) => <option key={id} value={id}>{t.name}</option>)}
            </select>
          </div>
        </div>
        <div className="row">
          <label htmlFor="mood">Personality</label>
          <select id="mood" className="planner" value={prefs.mood} onChange={(event) => set({ mood: mood(event.currentTarget.value) })}>
            {Object.entries(moods).map(([id, m]) => <option key={id} value={id}>{m.name}</option>)}
          </select>
        </div>
        <textarea
          className="say"
          aria-label="Your instructions for Flash"
          placeholder="Your instructions: call me Sam, keep it short, always use Chrome…"
          maxLength={1500}
          value={prefs.instructions}
          onChange={(event) => set({ instructions: event.currentTarget.value })}
        />
        {toggle('Listen on launch', prefs.autostart, () => set({ autostart: !prefs.autostart }))}
        {toggle('Speak replies', prefs.spoken, () => set({ spoken: !prefs.spoken }))}
        <div className="row">
          <label htmlFor="voice">Voice</label>
          <div className="pick">
            <select id="voice" className="planner" value={prefs.voice} onChange={(event) => set({ voice: speaker(event.currentTarget.value) })}>
              {Object.entries(voices).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
            </select>
            <button
              className="btn"
              disabled={!speech.ready}
              aria-label={playing ? 'Stop preview' : `Preview ${voices[prefs.voice]}`}
              onClick={() => go(() => invoke('preview_voice', { voice: playing ? '' : prefs.voice }))}
            >
              {playing ? 'Stop' : 'Preview'}
            </button>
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
        {permission('Screen', access.screen, 'screen')}
        {permission('Everything else', !!access.all, 'everything')}
        <div className="row">
          <span>Memory</span>
          <button className="btn" onClick={() => native ? go(() => action<string[]>('history'), setHistory) : setHistory([])}>History</button>
          <button className="btn" onClick={() => go(() => action('memory'))}>Open</button>
        </div>
        <div className="row">
          <span>Code folder</span>
          {project && <small style={{ flex: 1, textAlign: 'right' }}>{project.split('/').pop()}</small>}
          <button className="btn" onClick={() => go(() => invoke<string>('choose'), setProject)}>{project ? 'Change' : 'Choose'}</button>
        </div>
      </div>
      <div className="foot">
        {error || !loading ? <span className="fault" role="alert">{error || speech.error || hearing.error}</span> : (
          <div className="load">
            <span>{loading.text}</span>
            <progress aria-label={loading.text} max={loading.total || 1} value={loading.total ? loading.done : undefined} />
          </div>
        )}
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
