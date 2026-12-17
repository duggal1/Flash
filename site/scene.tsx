import { Finder, Sketch, Dictation, glide } from './features'
import React, { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import dusk from './photos/dusk.jpg'
import apple from './apple.svg'
import pointer from './pointer.svg'
import logo from './flash.svg'
import './scene.css'

const example = new URLSearchParams(location.search).get('example')
const duration = example ? 8 : 10
const secondsPerBeat = 1.5
const preview = new URLSearchParams(location.search).get('frame')
const stops = [
  [0, 67, 32],
  [1.45, 35, 33.5],
  [2.15, 33, 29],
  [3.2, 73, 24],
  [3.46, 73, 24],
  [4.01, 68, 29],
  [5.32, 12, 37],
  [5.54, 12, 37],
  [6.6, 40, 44],
  [7.35, 53, 44],
  [8.45, 73, 46],
  [10, 67, 32],
]
// Match the velocity on either side of a waypoint. Only clicks come to rest.
function point(t: number) {
  const end = stops.findIndex((stop) => stop[0] > t)
  const a = stops[end - 1],
    b = stops[end]
  const dt = b[0] - a[0]
  const f = (t - a[0]) / dt
  function velocity(i: number, axis: number) {
    const before = stops[i - 1] ?? stops[stops.length - 2]
    const after = stops[i + 1] ?? stops[1]
    const pos = stops[i]
    if ((before[1] === pos[1] && before[2] === pos[2]) || (after[1] === pos[1] && after[2] === pos[2]))
      return 0
    return (after[axis] - before[axis]) / ((after[0] - before[0] + duration) % duration)
  }
  function coordinate(axis: number) {
    const delta = b[axis] - a[axis]
    return (
      a[axis] +
      delta * f * f * (3 - 2 * f) +
      dt * f * (1 - f) * ((1 - f) * velocity(end - 1, axis) - f * velocity(end, axis))
    )
  }
  const bend = 16 * f * f * (1 - f) * (1 - f)
  return [coordinate(1), coordinate(2) - bend * (b[1] - a[1]) * 0.115]
}
function Bar({ title }: { title: string }) {
  return (
    <div className="bar">
      <i />
      <i />
      <i />
      <b>{title}</b>
    </div>
  )
}
function Scene() {
  const [time, setTime] = useState((Number(preview) / secondsPerBeat) % duration)
  useEffect(() => {
    if (preview !== null) return
    let frame: number
    const start = performance.now()
    function tick(now: number) {
      setTime((Math.max(0, now - start) / (1000 * secondsPerBeat)) % duration)
      frame = requestAnimationFrame(tick)
    }
    frame = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(frame)
  }, [])
  if (example === 'sketch') return <Sketch time={time} />
  if (example === 'dictation') return <Dictation time={time} />
  if (example === 'finder') return <Finder time={time} />
  const ramp = (a: number, b: number) => Math.min(1, Math.max(0, (time - a) / (b - a)))
  const ease = (a: number, b: number) => glide(ramp(a, b))
  const [x, y] = point(time)
  const press = [3.29, 5.4].reduce((n, t) => n + ease(t - 0.12, t) - ease(t, t + 0.21), 0)
  const split = ease(1.65, 3.02) - ease(8.8, 10)
  const highlight = ease(0.82, 1.68) - ease(2.85, 3.44)
  const event = ease(3.28, 3.91) - ease(8.95, 9.58)
  const reply = ease(5.36, 6.24) - ease(8.58, 9.8)
  const notes = ease(4.08, 5.1) - ease(8.36, 9.6)
  const write = (text: string, a: number, b: number) =>
    text.slice(0, Math.ceil(text.length * ramp(a, b)))
  const label =
    time < 2.2 || time > 9.28
      ? 'Book Maya’s review and draft a reply'
      : time < 4.35
        ? 'Adding the design review'
        : time < 7.46
          ? 'Preparing the agenda and reply'
          : 'Event added · Agenda ready · Reply drafted'
  const fade = Math.min(...[2.2, 4.35, 7.46, 9.28].map((t) => ease(t, t + (time < t ? -0.21 : 0.26))))
  return (
    <div className="screen">
      <div className="menu">
        <img src={apple} alt="" />
        <b>{time > 2.4 && time < 5.2 ? 'Calendar' : 'Mail'}</b> File　 Edit　 View　 Window　 Help
        <span>Mon 10:24 AM</span>
      </div>
      <article
        className="mail"
        style={{
          transform: `translate3d(${18 * (1 - split)}cqw,${-3 * reply}cqw,0) scale(${1.14 - 0.14 * split})`,
        }}
      >
        <Bar title="Inbox" />
        <div className="message">
          <div className="sender">
            <div className="avatar">
              <img src={dusk} alt="" />
            </div>
            <div>
              Maya Chen<small>To me</small>
            </div>
            <time>10:21 AM</time>
          </div>
          <h2>Design review</h2>
          <p>
            Can we review the prototype on
            <br />
            <mark style={{ backgroundSize: `${highlight * 100}% 100%` }}>Tuesday at 2 PM</mark> for 30
            minutes?
          </p>
          <div className="replyLink">↩　Reply</div>
        </div>
        <div
          className="draft"
          style={{ opacity: reply, transform: `translateY(${(1 - reply) * 3}cqw)` }}
        >
          <small>Draft　·　To Maya Chen</small>
          {write('Tuesday at 2 works. I’ll bring the prototype.', 5.88, 7.35)}
          <i />
        </div>
      </article>
      <article
        className="calendar"
        style={{
          opacity: split,
          transform: `translate3d(${10 * (1 - split)}cqw,${7 * (1 - split)}cqw,0) scale(${0.85 + 0.15 * split})`,
        }}
      >
        <Bar title="Calendar" />
        <h2>
          Tuesday <span>15</span>
        </h2>
        <div className="slot">1 PM</div>
        <div className="slot">2 PM</div>
        <div className="slot">3 PM</div>
        <div className="event" style={{ opacity: event, transform: `scale(${0.85 + 0.15 * event})` }}>
          <b>{write('Design review', 3.4, 4.04)}</b>2:00 – 2:30 PM
        </div>
      </article>
      <article
        className="agenda"
        style={{
          opacity: notes,
          transform: `translate3d(0,${12 * (1 - notes)}cqw,0) scale(${0.94 + 0.06 * notes})`,
        }}
      >
        <Bar title="Notes" />
        <h2>Review agenda</h2>
        <p>{write('1. Walk through the prototype', 4.71, 5.97)}</p>
        <p>{write('2. Collect feedback', 5.97, 6.89)}</p>
      </article>
      <div
        className="command glass"
        style={{ width: `${52 - 12 * (ease(2, 2.65) - ease(7.28, 7.94))}cqw` }}
      >
        <img src={logo} alt="" />
        <span style={{ opacity: fade, transform: `translateY(${(1 - fade) * 0.6}cqw)` }}>{label}</span>
        <i />
      </div>
      <img
        className="arrow"
        src={pointer}
        alt=""
        style={{ transform: `translate3d(${x}cqw,${y}cqw,0) scale(${1 - 0.24 * press})` }}
      />
    </div>
  )
}
const root = document.querySelector('.computer')
if (root) createRoot(root).render(<Scene />)
