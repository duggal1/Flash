import React, { useEffect, useId, useRef, useState } from 'react'

/** The scene on the way out melts while the next one condenses in the same place. */
export function Swap({ id, children }: { id: string; children: React.ReactNode }) {
  const [now, setNow] = useState(id)
  const [gone, setGone] = useState<{ id: string; node: React.ReactNode } | null>(null)
  const last = useRef(children)
  if (now !== id) {
    setGone({ id: now, node: last.current })
    setNow(id)
  }
  useEffect(() => void (last.current = children))
  useEffect(() => {
    if (!gone) return
    const t = setTimeout(() => setGone(null), 460)
    return () => clearTimeout(t)
  }, [gone])
  return (
    <div className="stage">
      {gone && gone.id !== id && <div key={gone.id} className="scene leave" aria-hidden="true">{gone.node}</div>}
      <div key={id} className="scene">{children}</div>
    </div>
  )
}

/** The living drop, with the logo or a glyph floating in it. */
export function Drop({ glyph, fill, done }: { glyph?: React.ReactNode; fill?: number; done?: boolean }) {
  return (
    <div className={done ? 'drop done' : 'drop'} aria-hidden="true">
      {fill !== undefined && <><i className="tide" style={{ '--fill': fill } as React.CSSProperties} /><i className="tide" style={{ '--fill': fill } as React.CSSProperties} /></>}
      {glyph ?? <img src="/logo.svg" alt="" draggable={false} />}
      <svg className="tick" viewBox="0 0 24 24"><path d="M5 12.5 10 17.5 19 7" /></svg>
    </div>
  )
}

export const Mic = () => (
  <svg className="glyph" viewBox="0 0 48 48" aria-hidden="true">
    <rect x="16" y="5" width="16" height="25" rx="8" />
    <path d="M9 23a15 15 0 0 0 30 0M24 38v6" />
  </svg>
)

/**
 * A small System Settings privacy list. Until macOS says yes, Flash's cursor shows the move:
 * carry Flash in (or press +), then turn it on. Once allowed, the row simply stays on.
 */
export function List({ title, on, drag }: { title: string; on: boolean; drag: boolean }) {
  return (
    <div className={`list${on ? ' on' : ' demo'}${drag ? ' drag' : ' plus'}`} aria-hidden="true">
      <div className="bar"><i className="back" />{title}</div>
      {[0.62, 0.44].map((w, i) => (
        <div className="item" key={i}><i className="app" /><i className="name" style={{ width: `${w * 100}%` }} /><span className="switch mini" /></div>
      ))}
      <div className="item flash"><img src="/logo.svg" alt="" draggable={false} /><b>Flash</b><span className="switch mini" aria-checked={on} /></div>
      <div className="tools"><i>+</i><i>−</i></div>
      {!on && <><img className="ghost" src="/logo.svg" alt="" draggable={false} /><img className="hand" src="/cursor.svg" alt="" draggable={false} /></>}
    </div>
  )
}

/**
 * The installed app itself, ready to carry into the list. A clear AppKit patch lies over this
 * tile and takes the press, so the drag lands in System Settings as Flash.app, as from Finder.
 */
export function Carry({ place }: { place: (rect: number[] | null, owner: string) => Promise<unknown> }) {
  const box = useRef<HTMLDivElement>(null)
  const owner = useId()
  useEffect(() => {
    const el = box.current
    // The copy melting away in the last scene never takes the press.
    if (!el || el.closest('.leave')) return
    // Layout position, without the scene's arrival transform.
    const measure = () => {
      let x = 0, y = 0
      for (let n: HTMLElement | null = el; n; n = n.offsetParent as HTMLElement | null) x += n.offsetLeft, y += n.offsetTop
      place([x, y, el.offsetWidth, el.offsetHeight], owner).catch(() => {})
    }
    measure()
    const late = setTimeout(measure, 400)
    addEventListener('resize', measure)
    return () => (clearTimeout(late), removeEventListener('resize', measure), void place(null, owner).catch(() => {}))
  }, [])
  return (
    <div className="carry" ref={box} aria-label="Drag Flash into the list" role="img">
      <img src="/logo.svg" alt="" draggable={false} />
      <span><b>Flash</b><small>Drag into the list</small></span>
    </div>
  )
}

/** A folder with Flash gliding into it. */
export function Move() {
  return (
    <div className="move" aria-hidden="true">
      <img className="from" src="/logo.svg" alt="" draggable={false} />
      <i className="path" />
      <div className="folder"><i /><img src="/logo.svg" alt="" draggable={false} /></div>
    </div>
  )
}
