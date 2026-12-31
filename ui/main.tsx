import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import '@fontsource-variable/instrument-sans/index.css'
import './style.css'
import { Reviews, review } from './Reviews'
import { Words } from './Words'
import { Select } from './Select'
import { Carry, Drop, List, Mic, Move, Swap } from './Setup'

const native = isTauri()
const cursorSpeeds = [
  { id: 'slow', name: 'Slow', duration: 2 },
  { id: 'normal', name: 'Normal', duration: 1 },
  { id: 'fast', name: 'Fast', duration: 0.5 },
  { id: 'fastest', name: 'Fastest', duration: 0.25 },
]
function cursorDuration(id: unknown) {
  return cursorSpeeds.find((s) => s.id === id)?.duration ?? 1
}
// How Flash talks. Their own instructions are added after it.
const moods = {
  friendly: { name: 'Friendly', text: 'Warm, upbeat and kind, like a close friend.' },
  flirty: { name: 'Flirty', text: 'Warm, subtly flirty in conversation. Keep task updates short.' },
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
  sky: { name: 'Sky', hi: '#94e2ff', live: '#00a6f4', lo: '#0077bf' },
  flash: { name: 'Flash pink', hi: '#ff9cc4', live: '#fa428d', lo: '#c71f68' },
  ember: { name: 'Orange', hi: '#ffb48c', live: '#ff6b2c', lo: '#cc4310' },
  citrine: { name: 'Citrine', hi: '#ffdc7a', live: '#f5ac12', lo: '#b87700' },
  jade: { name: 'Jade', hi: '#86e8c2', live: '#14b884', lo: '#087a57' },
  lagoon: { name: 'Blue', hi: '#9cc4ff', live: '#3482ff', lo: '#1750c4' },
  iris: { name: 'Iris', hi: '#c9b6ff', live: '#8b5cf6', lo: '#5a2fcf' },
  graphite: { name: 'Graphite', hi: '#c3c7cf', live: '#6b7280', lo: '#3b4049' },
}
type Theme = keyof typeof themes
function theme(value: unknown): Theme {
  return typeof value === 'string' && Object.hasOwn(themes, value) ? (value as Theme) : 'sky'
}
function paint(t: Theme) {
  const style = document.documentElement.style
  for (const key of ['hi', 'live', 'lo'] as const) style.setProperty(`--${key}`, themes[t][key])
}
const defaults = { motion: 1, sensitivity: 70, speed: 100, spoken: true, autostart: true, macSound: false }
type Planner = 'haiku' | 'gpt-6.1-terra'
function planner(value: unknown): Planner {
  return value === 'haiku' ? 'haiku' : 'gpt-6.1-terra'
}
const voices = { juniper: 'Juniper', everly: 'Everly', bryony: 'Bryony', zoey: 'Zoey', harper: 'Harper' }
type Voice = keyof typeof voices
function speaker(value: unknown): Voice {
  return typeof value === 'string' && Object.hasOwn(voices, value) ? value as Voice : 'juniper'
}
type Prefs = typeof defaults & { model: Planner; voice: Voice; theme: Theme; mood: Mood; instructions: string }
type Access = { mic: boolean; access: boolean; screen: boolean; missing?: string[]; disk?: 'denied' | 'detected' | 'unknown'; requestPermissions?: boolean; drag?: boolean; placed?: boolean }
type Brain = { ready?: boolean; error?: string }
// Setup, in order. Moving into Applications appears only for a copy macOS runs from a download.
type Stage = 'hello' | 'move' | 'mic' | 'access' | 'screen' | 'all' | 'disk' | 'try'
const stageNames: Stage[] = ['hello', 'move', 'mic', 'access', 'screen', 'all', 'disk', 'try']
const stageOf = (v: unknown): Stage | null => (stageNames.includes(v as Stage) ? (v as Stage) : null)
type Model = { ready?: boolean; downloading?: boolean; done?: number; total?: number; error?: string }
// Settings are split so nothing scrolls or clips at the fixed window size.
const tabs = [
  { id: 'general', name: 'General' },
  { id: 'voice', name: 'Voice' },
  { id: 'permissions', name: 'Permissions' },
] as const
type Tab = (typeof tabs)[number]['id']
const tabOf = (v: unknown): Tab => (tabs.some((t) => t.id === v) ? (v as Tab) : 'general')
const speeds = [
  { id: '80', name: 'Slower' },
  { id: '100', name: 'Normal' },
  { id: '125', name: 'Faster' },
  { id: '150', name: 'Fastest' },
]

const read = (key: string) => {
  try {
    return JSON.parse(localStorage.getItem(key) || 'null')
  } catch {
    return null
  }
}
function load(): Prefs {
  const saved: unknown = read('flash.voice')
  if (!saved || typeof saved !== 'object') return { ...defaults, model: 'gpt-6.1-terra', voice: 'juniper', theme: 'sky', mood: 'friendly', instructions: '' }
  return {
    mood: mood('mood' in saved ? saved.mood : undefined),
    instructions: 'instructions' in saved && typeof saved.instructions === 'string' ? saved.instructions.slice(0, 1500) : '',
    theme: 'paletteVersion' in saved || ('theme' in saved && saved.theme !== 'flash') ? theme('theme' in saved ? saved.theme : undefined) : 'sky',
    model: planner('model' in saved ? saved.model : undefined),
    voice: 'voice' in saved && ('paletteVersion' in saved || saved.voice !== 'zoey') ? speaker(saved.voice) : 'juniper',
    spoken: 'spoken' in saved && typeof saved.spoken === 'boolean' ? saved.spoken : defaults.spoken,
    autostart: 'autostart' in saved && typeof saved.autostart === 'boolean' ? saved.autostart : defaults.autostart,
    macSound: 'macSound' in saved && typeof saved.macSound === 'boolean' ? saved.macSound : defaults.macSound,
    motion: 'motion' in saved && typeof saved.motion === 'number' && cursorSpeeds.some((s) => s.duration === saved.motion)
      ? saved.motion : defaults.motion,
    speed: 'speed' in saved && typeof saved.speed === 'number' && saved.speed >= 60 && saved.speed <= 200 ? saved.speed : defaults.speed,
    sensitivity: 'sensitivity' in saved && typeof saved.sensitivity === 'number' &&
      Number.isInteger(saved.sensitivity) && saved.sensitivity >= 0 && saved.sensitivity <= 100
      ? saved.sensitivity : defaults.sensitivity,
  }
}
const sent = ({ theme, mood, instructions, ...prefs }: Prefs) => ({
  ...prefs,
  color: themes[theme].live,
  personality: `${moods[mood].text} ${instructions.trim()}`.trim(),
})
const action = <T,>(name: string) => invoke<T>('setup_action', { name })
const preview = new URLSearchParams(native ? '' : location.search)

function App() {
  const [prefs, setPrefs] = useState(() => ({ ...load(), ...(preview.has('theme') && { theme: theme(preview.get('theme')) }) }))
  useEffect(() => paint(prefs.theme), [prefs.theme])
  const [access, setAccess] = useState<Access>({
    mic: preview.has('allowed'), access: preview.has('allowed'), screen: preview.has('allowed'), missing: preview.has('allowed') ? [] : undefined, disk: preview.has('allowed') ? 'detected' : 'unknown',
    drag: !preview.has('plus'), placed: !preview.has('downloaded'),
  })
  const otherAccess = access.missing?.length === 0
  const diskDetected = access.disk === 'detected'
  const stages = stageNames.filter((s) => s !== 'move' || access.placed === false)
  const [stage, setStage] = useState<Stage | null>(() =>
    native ? (read('flash.ready') ? null : stageOf(read('flash.step')) ?? 'hello') : preview.has('step') ? stages[Number(preview.get('step'))] ?? 'hello' : null)
  // Opened from Settings for one permission: back to Settings once it is on.
  const [guided, setGuided] = useState(false)
  const [recording, setRecording] = useState(false)
  useEffect(() => { invoke<boolean>('recording', { on: null }).then(setRecording, () => {}) }, [])
  const record = (on: boolean) => invoke<boolean>('recording', { on }).then(setRecording, () => {})
  const [brain, setBrain] = useState<Brain | null>(native ? null : { ready: true })
  const [hearing, setHearing] = useState<Model>(preview.has('loading') ? { downloading: true, done: 43, total: 100 } : { ready: !native })
  const [speech, setSpeech] = useState<Model>(preview.has('loading') ? { downloading: true, done: 72, total: 100 } : { ready: !native })
  const [playing, setPlaying] = useState('')
  const [visible, setVisible] = useState(!native)
  const [mic, setMic] = useState(preview.has('allowed'))
  const [echo, setEcho] = useState<boolean | null>(native ? null : true)
  const [tab, setTab] = useState<Tab>(() => tabOf(preview.get('tab') ?? read('flash.tab')))
  useEffect(() => localStorage.setItem('flash.tab', JSON.stringify(tab)), [tab])
  const [history, setHistory] = useState<string[] | null>(null)
  const [heard, setHeard] = useState(false)
  const [reviewing, setReviewing] = useState(false)
  const [opening, setOpening] = useState(false)
  const [project, setProject] = useState('')
  const [error, setError] = useState('')
  const first = useRef(true)
  const setup = stage !== null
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
          else if (kind === 'brain') setBrain(value as Brain)
          else if (kind === 'preview') setPlaying(String(value))
          else if (kind === 'mic') setMic(!!value)
          else if (kind === 'echo') setEcho(!!value)
          else if (kind === 'voice_setting' && value && typeof value === 'object') {
            if ('autostart' in value && typeof value.autostart === 'boolean') set({ autostart: value.autostart })
            if ('recording' in value && typeof value.recording === 'boolean') setRecording(value.recording)
            if ('macSound' in value && typeof value.macSound === 'boolean') set({ macSound: value.macSound })
            if ('theme' in value) set({ theme: theme(value.theme) })
            if ('mood' in value) set({ mood: mood(value.mood) })
            if ('spoken' in value && typeof value.spoken === 'boolean') set({ spoken: value.spoken })
            if ('voice' in value) set({ voice: speaker(value.voice) })
            if ('speed' in value && typeof value.speed === 'number') set({ speed: value.speed })
            if ('sensitivity' in value && typeof value.sensitivity === 'number' && Number.isInteger(value.sensitivity) && value.sensitivity >= 0 && value.sensitivity <= 100) {
              set({ sensitivity: value.sensitivity })
            }
          }
          else if (kind === 'review_mode') setReviewing(value === true)
          else if (kind === 'project') setProject(String(value))
          else if (kind === 'error' && !id) setError(String(value))
        }),
        await listen<string>('permission_setup', ({ payload }) => {
          setTab('permissions')
          setReviewing(false)
          if (payload === 'disk') guide('disk')
          else setStage(null)
        }),
        await listen<boolean>('visibility', (e) => setVisible(e.payload)),
      )
      const model = planner(await invoke<unknown>('current_planner'))
      if (model !== prefs.model) set({ model })
      await invoke('settings', sent({ ...prefs, model }))
      const allowed = await invoke<Access>('boot')
      setAccess(allowed)
      if (allowed.requestPermissions) {
        setTab('permissions')
        setReviewing(false)
        if (allowed.disk !== 'detected') guide('disk')
        else setStage(null)
        await getCurrentWindow().show()
        setVisible(true)
        await action('everything')
        return
      }
      if (await review('snapshot')) setReviewing(true)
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
    if (native) localStorage.setItem('flash.voice', JSON.stringify({ ...prefs, paletteVersion: 1 }))
    if (first.current) return void (first.current = false)
    const id = setTimeout(() => go(() => invoke('settings', sent(prefs))), 130)
    return () => clearTimeout(id)
  }, [prefs])

  useEffect(() => {
    if (!native || !visible) return
    let pending = false
    let active = true
    const refresh = async () => {
      if (pending || document.hidden) return
      pending = true
      try {
        const next = await action<Access>('permissions')
        if (active) setAccess(prev => JSON.stringify(prev) === JSON.stringify(next) ? prev : next)
      } catch (e) { if (active) fail(e) }
      finally { pending = false }
    }
    refresh()
    const id = setInterval(refresh, setup ? 700 : 2200)
    return () => { active = false; clearInterval(id) }
  }, [visible, setup])

  useEffect(() => {
    if (native && stage) localStorage.setItem('flash.step', JSON.stringify(stage))
  }, [stage])
  const allowed = (s: Stage | null) =>
    s === 'mic' ? access.mic : s === 'access' ? access.access : s === 'screen' ? access.screen : s === 'all' ? otherAccess : s === 'disk' ? diskDetected : s === 'move' && !!access.placed
  const next = () => {
    if (guided) return setGuided(false), setStage(null)
    setStage(stages[stages.indexOf(stage!) + 1] ?? 'try')
  }
  // A screen moves on by itself the moment macOS says yes.
  useEffect(() => {
    if (!allowed(stage)) return
    const id = setTimeout(next, 900)
    return () => clearTimeout(id)
  }, [stage, access.mic, access.access, access.screen, otherAccess, diskDetected, access.placed])
  const guide = (s: Stage) => (setError(''), setGuided(true), setStage(s))

  if (stage) {
    const share = hearing.downloading && hearing.total ? Math.floor(((hearing.done ?? 0) / hearing.total) * 100) : -1
    const listenNow = () => go(() => (guided ? action('microphone') : invoke('microphone', { on: true })))
    const finish = () => {
      localStorage.setItem('flash.ready', 'true')
      localStorage.removeItem('flash.step')
      setError('')
      setGuided(false)
      setStage(null)
      go(() => action('close'))
    }
    const move = () => go(() => action('install'), () => {
      localStorage.setItem('flash.step', JSON.stringify('mic'))
      go(() => action('quit'))
    })
    const drag = access.drag !== false
    const carry = (on: boolean) => drag && !on && <Carry place={(rect, owner) => (native ? invoke('grip', { rect, owner }) : Promise.resolve())} />
    const turnOn = drag ? 'Turn on Flash in the list, or drag it in.' : 'Turn on Flash in the list, or press + to add it.'
    const [head, line, label, act, skip, scene] = ({
      hello: ['Talk to your Mac', 'Say what you want done. It happens.', 'Continue', next, undefined, <Drop />],
      move: ['Move Flash to Applications', 'macOS keeps approvals only for apps in there. Flash reopens itself.', 'Move', move, next, <Move />],
      mic: access.mic
        ? ['Microphone on', 'Your voice is turned into text on this Mac.', '', undefined, undefined, <Drop glyph={<Mic />} done />]
        : ['Turn on the microphone', 'Your voice is turned into text on this Mac.', 'Allow', listenNow, next, <Drop glyph={<Mic />} />],
      access: access.access
        ? ['App control on', 'Flash can click and type for you.', '', undefined, undefined, <List title="Accessibility" on drag={drag} />]
        : ['Allow app control', turnOn, 'Open Settings', () => go(() => action('access')), next, <><List title="Accessibility" on={false} drag={drag} />{carry(false)}</>],
      screen: access.screen
        ? ['Flash can see', 'It looks only while it works on something you asked.', '', undefined, undefined, <List title="Screen & System Audio Recording" on drag={drag} />]
        : ['Let Flash see the screen', 'Turn on Flash in the list. If macOS reopens Flash, setup picks up here.', 'Open Settings', () => go(() => action('screen')), next,
          <><List title="Screen & System Audio Recording" on={false} drag={drag} />{carry(false)}</>],
      all: otherAccess
        ? ['App permissions ready', 'Full Disk Access is checked separately.', '', undefined, undefined, <Drop done />]
        : ['Allow other permissions', access.missing?.join(', ') || 'Input, automation, calendars, reminders, contacts and photos.', 'Request permissions', () => go(() => action('everything')), next, <Drop />],
      disk: diskDetected
        ? ['Protected folders readable', 'Check Flash’s switch in Full Disk Access to confirm.', 'Open Settings', () => go(() => action('disk')), next, <List title="Full Disk Access" on drag={drag} />]
        : ['Full Disk Access', drag ? 'Drag Flash into the list, then approve in macOS. Reopen Flash if prompted.' : 'Press +, choose Flash and approve in macOS. Reopen Flash if prompted.', 'Open Settings', () => go(() => action('disk')), next,
          <><List title="Full Disk Access" on={false} drag={drag} />{carry(false)}</>],
      try: heard
        ? ['You’re set', 'Just talk. Answers open under the pill.', 'Done', finish, undefined, <Drop done />]
        : mic
          ? ['Say “Open Safari”', 'It’s listening.', '', undefined, finish, <Drop fill={hearing.total ? 0.15 + (0.75 * (hearing.done ?? 0)) / hearing.total : 0.55} />]
          : ['Say “Open Safari”', 'Turn the microphone on first.', 'Turn On', listenNow, finish, <Drop />],
    } as Record<Stage, [string, string, string, (() => void) | undefined, (() => void) | undefined, React.ReactNode]>)[stage]
    const waiting = act === listenNow && !guided && !!hearing.downloading
    // What thinks for Flash, and whether it can yet. Downloads come first: nothing hears without them.
    const thinker = prefs.model === 'gpt-6.1-terra' ? 'Codex' : 'Claude Code'
    const [tone, status] = share >= 0
      ? ['wait', `Getting hearing ready · ${share}%`]
      : brain?.ready ? ['ok', `${thinker} is ready`]
      : brain?.error ? ['bad', /install/i.test(brain.error) ? `Install ${thinker} to start` : /log ?in|auth/i.test(brain.error) ? `Sign in to ${thinker} to start` : brain.error]
      : ['wait', `Waking ${thinker}`]
    const at = stages.indexOf(stage)
    return (
      <main className="glass setup">
        <Swap id={stage}>{scene}</Swap>
        <Words as="h1" text={head} />
        <Words text={line} />
        <div className="acts">
          {label && (
            <button className="btn main" disabled={waiting} onClick={act}>
              {waiting ? `Getting ready${share >= 0 ? ` ${share}%` : ''}` : label}
            </button>
          )}
          {skip && <button className="btn bare" onClick={skip}>{guided ? 'Back' : 'Skip'}</button>}
        </div>
        <div className="fault" role="alert">{error || (waiting && hearing.error)}</div>
        <footer className="progress">
          <p className={`state ${tone}`} role="status"><i aria-hidden="true" />{status}</p>
          {!guided && (
            <div className="dots" aria-label={`Step ${at + 1} of ${stages.length}`} role="img">
              {stages.map((s, i) => <i key={s} className={i === at ? 'on' : i < at ? 'past' : ''} />)}
            </div>
          )}
        </footer>
      </main>
    )
  }

  const toggle = (label: string, on: boolean, change: () => void, hint?: string) => (
    <div className="row">
      <span className="label">
        {label}
        {hint && <small className="hint">{hint}</small>}
      </span>
      <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={change} />
    </div>
  )
  const permission = (label: string, hint: string, on: boolean, stage: Stage) => (
    <div className="row">
      <span className="label">
        {label}
        <small className="hint">{hint}</small>
      </span>
      {on ? <small className="granted"><i aria-hidden="true" />Allowed</small> : <button className="btn" onClick={() => guide(stage)}>Allow</button>}
    </div>
  )
  const point = (e: React.PointerEvent) => {
    const box = e.currentTarget.getBoundingClientRect()
    set({ sensitivity: Math.round(Math.min(1, Math.max(0, (e.clientX - box.left - 10) / (box.width - 20))) * 100) })
  }
  if (reviewing) return <Reviews close={() => setReviewing(false)} />
  if (history !== null) {
    return (
      <main className="glass">
        <div className="glass-light" aria-hidden="true" />
        <div className="row">
          <span>Last 24 hours</span>
          <button className="btn" onClick={() => setHistory(null)}>Back</button>
        </div>
        <section aria-label="Session history" className="history">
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
  const missing = [access.mic, access.access, access.screen, otherAccess, diskDetected].filter((on) => !on).length
  const general = (
    <>
      <div className="row">
        <span>Planner</span>
        <Select
          label="Planner"
          value={prefs.model}
          onChange={(id) => set({ model: planner(id) })}
          options={[
            { id: 'gpt-6.1-terra', name: 'Codex · 6.1 Terra' },
            { id: 'haiku', name: 'Claude Code' },
          ]}
        />
      </div>
      <div className="row">
        <span>Theme</span>
        <Select label="Theme" value={prefs.theme} onChange={(id) => set({ theme: theme(id) })}
          options={Object.entries(themes).map(([id, t]) => ({ id, name: t.name, swatch: t.live }))} />
      </div>
      <div className="row">
        <span>Cursor speed</span>
        <Select label="Cursor speed" value={cursorSpeeds.find((s) => s.duration === prefs.motion)?.id ?? 'normal'}
          onChange={(id) => set({ motion: cursorDuration(id) })} options={cursorSpeeds} />
      </div>
      <div className="row">
        <span>Personality</span>
        <Select label="Personality" value={prefs.mood} onChange={(id) => set({ mood: mood(id) })} options={Object.entries(moods).map(([id, m]) => ({ id, name: m.name }))} />
      </div>
      <textarea
        className="say"
        aria-label="Your instructions for Flash"
        placeholder="Your instructions: call me Sam, always use Chrome…"
        maxLength={1500}
        value={prefs.instructions}
        onChange={(event) => set({ instructions: event.currentTarget.value })}
      />
      {toggle('Listen on launch', prefs.autostart, () => set({ autostart: !prefs.autostart }))}
      <div className="row">
        <span>Memory</span>
        <div className="pick">
          <button className="btn" onClick={() => native ? go(() => action<string[]>('history'), setHistory) : setHistory([])}>History</button>
          <button className="btn" onClick={() => go(() => action('memory'))}>Open</button>
        </div>
      </div>
      <div className="row">
        <span className="label">Code folder{project && <small className="folder-name">{project.split('/').pop()}</small>}</span>
        <div className="pick">
          {project && <button className="btn bare" disabled={opening} title={project} onClick={() => {
            setOpening(true)
            setError('')
            void review('open').then(() => setReviewing(true)).catch(fail).finally(() => setOpening(false))
          }}>{opening ? 'Opening…' : 'Review'}</button>}
          <button className="btn" disabled={opening} title={project} onClick={() => go(() => invoke<string>('choose'), setProject)}>{project ? 'Change' : 'Choose'}</button>
        </div>
      </div>
    </>
  )
  const voice = (
    <>
      {toggle('Speak replies', prefs.spoken, () => set({ spoken: !prefs.spoken }), 'Brief task updates and spoken answers.')}
      <div className="row">
        <span>Voice</span>
        <div className="pick">
          <Select label="Voice" width={112} value={prefs.voice} onChange={(id) => set({ voice: speaker(id) })} options={Object.entries(voices).map(([id, name]) => ({ id, name }))} />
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
        <span>Speaking speed</span>
        <Select label="Speaking speed" value={String(speeds.find((s) => Number(s.id) === prefs.speed)?.id ?? '100')}
          onChange={(id) => set({ speed: Number(id) })} options={speeds} />
      </div>
      <div className="row">
        <span className="label">
          Sensitivity
          <small className="hint">Lower ignores more room noise.</small>
        </span>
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
      {toggle('Hear the Mac', prefs.macSound, () => set({ macSound: !prefs.macSound }), 'Enable system audio for captions and playback detection.')}
      {toggle('Record everything', recording, () => record(!recording), 'Voice, the Mac’s own sound when Flash may hear it, screen, every plan, time and failure. Kept only on this Mac, for fixing Flash.')}
      {recording && (
        <div className="row">
          <span className="label">Recordings</span>
          <button className="btn" onClick={() => action('recordings')}>Open folder</button>
        </div>
      )}
      <p className={`state ${echo === false ? 'bad' : echo ? 'ok' : 'wait'}`} role="status">
        <i aria-hidden="true" />
        {echo === null ? 'Microphone starting' : echo ? 'Echo cancellation and noise suppression on' : 'Echo cancellation unavailable on this device'}
      </p>
    </>
  )
  const permissions = (
    <>
      {permission('Microphone', 'Hears you, on this Mac.', access.mic, 'mic')}
      {permission('App control', 'Clicks and types for you.', access.access, 'access')}
      {permission('Screen', 'Sees what it works on.', access.screen, 'screen')}
      <div className="row">
        <span className="label">Full Disk Access<small className="hint">{diskDetected ? 'Protected folders readable' : access.disk === 'denied' ? 'Protected folders blocked' : 'Check in System Settings'}</small></span>
        <button className="btn" onClick={() => { guide('disk'); go(() => action('disk')) }}>Open Settings</button>
      </div>
      {permission('Other permissions', access.missing?.join(', ') || 'Input, automation, calendars, reminders, contacts and photos.', otherAccess, 'all')}
      <p className="note">macOS requires your approval. Automation permissions are specific to each app.</p>
    </>
  )
  return (
    <main className="glass">
      <div className="glass-light" aria-hidden="true" />
      <div className="tabs" role="tablist" aria-label="Settings" style={{ '--i': tabs.findIndex((t) => t.id === tab) } as React.CSSProperties}>
        <i className="knob" aria-hidden="true" />
        {tabs.map((t) => (
          <button key={t.id} role="tab" id={`tab-${t.id}`} aria-selected={tab === t.id} aria-controls="panel" tabIndex={tab === t.id ? 0 : -1}
            onClick={() => setTab(t.id)}
            onKeyDown={(e) => {
              const index = tabs.findIndex((x) => x.id === t.id)
              const target = { ArrowRight: index + 1, ArrowLeft: index - 1, Home: 0, End: tabs.length - 1 }[e.key]
              if (target === undefined) return
              e.preventDefault()
              const next = tabs[(target + tabs.length) % tabs.length]
              setTab(next.id)
              document.getElementById(`tab-${next.id}`)?.focus()
            }}>
            {t.name}
            {t.id === 'permissions' && missing > 0 && <b className="badge" aria-label={`${missing} not allowed`}>{missing}</b>}
          </button>
        ))}
      </div>
      <section className="panel" id="panel" role="tabpanel" aria-labelledby={`tab-${tab}`} key={tab}>
        {tab === 'general' ? general : tab === 'voice' ? voice : permissions}
      </section>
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
