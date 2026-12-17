import cliffs from './photos/cliffs.jpg'
import sail from './photos/sail.jpg'
import dusk from './photos/dusk.jpg'
import harbor from './photos/harbor.jpg'
import React from 'react'
import pointer from './pointer.svg'
import logo from './flash.svg'
import './features.css'

const clamp = (x: number) => Math.min(1, Math.max(0, x))
// Ease in and out with zero velocity and acceleration at both ends.
export function glide(x: number) {
  const u = clamp(x)
  return u * u * u * (10 + u * (6 * u - 15))
}
function travel(time: number, start: number, span: number) {
  return glide((time - start) / span)
}
function Voice({ text, next, progress }: { text: string; next: string; progress: number }) {
  return (
    <div className="voice glass">
      <img src={logo} alt="" />
      <div>
        {[text, next].map((line, i) => (
          <span
            key={line}
            style={{
              transform: `translateY(${(i - progress) * 135}%)`,
              opacity: 1 - Math.abs(i - progress),
            }}
          >
            {line}
          </span>
        ))}
      </div>
      <i />
    </div>
  )
}
function Desktop({ children, kind }: { children: React.ReactNode; kind: string }) {
  return (
    <div className={'stage ' + kind}>
      <div className="silk" />
      {children}
    </div>
  )
}
const albums = ['Studio', 'Coast', 'Archive']
const photos = [cliffs, harbor, dusk]
export function Finder({ time: t }: { time: number }) {
  const step = (at: number, d = 1) => travel(t, at, d)
  const flight = step(1.38, 1.48)
  const open = step(2.85, 1.45) - step(6.74, 1.26)
  const down = step(2.69, 0.29) - step(2.88, 0.46)
  const exit = step(5.94, 2.06)
  const x = 77 - 26 * flight + 18 * step(3.44, 2.3) + 8 * exit
  const y = 39 - 14 * flight - 7 * Math.sin(Math.PI * flight) + 8 * step(3.44, 2.3) + 6 * exit
  return (
    <Desktop kind="finder">
      <div className="sheet" style={{ transform: `scale(${1 + 0.045 * open})` }}>
        <div className="tools">
          <i />
          <i />
          <i />
          <b>
            Pictures <span style={{ opacity: open }}> ›　Coast</span>
          </b>
        </div>
        <div className="files">
          {albums.map((name, i) => {
            const badge = step(0.28 + i * 0.14, 0.83) - step(2.84, 0.55)
            const reveal = step(2.97 + i * 0.13, 1.48) - step(6.5 + i * 0.09, 1.22)
            return (
              <div className="file" key={name}>
                <div
                  className="folder"
                  style={{
                    opacity: 1 - open,
                    transform: `translateY(${-6 * open}cqw) scale(${1 - 0.17 * open - (i === 1 ? down * 0.1 : 0)})`,
                  }}
                >
                  <svg viewBox="0 0 160 120">
                    <defs>
                      <linearGradient id={name} x2="0" y2="1">
                        <stop stopColor="#ffafd2" />
                        <stop offset="1" stopColor="#ec4084" />
                      </linearGradient>
                    </defs>
                    <path
                      fill="#c72868"
                      d="M4 16Q4 6 14 6H59Q64 6 70 13L76 18H145Q156 18 156 29V104H4Z"
                    />
                    <rect x="10" y="24" width="140" height="62" rx="5" fill="#fff2fa" />
                    <rect x="4" y="29" width="152" height="86" rx="9" fill={'url(#' + name + ')'} />
                  </svg>
                  <span>{name}</span>
                  <b style={{ opacity: badge, transform: `scale(${0.45 + 0.55 * badge})` }}>{i + 1}</b>
                </div>
                <div
                  className="print"
                  style={{
                    opacity: reveal,
                    transform: `translate3d(${(1 - i) * (1 - reveal) * 23}cqw,${(1 - reveal) * 6}cqw,0) scale(${0.42 + 0.58 * reveal})`,
                  }}
                >
                  <div className="photo">
                    <img src={photos[i]} alt="" />
                  </div>
                  <span>{['Cliffs', 'Sail', 'Dusk'][i]}.jpg</span>
                </div>
              </div>
            )
          })}
        </div>
      </div>
      <Voice text="Show numbers" next="Press two" progress={step(1.61, 0.8) - step(6.64, 1)} />
      <img
        src={pointer}
        className="tip"
        alt=""
        style={{ transform: `translate3d(${x}cqw,${y}cqw,0) scale(${1 - down * 0.25})` }}
      />
    </Desktop>
  )
}

const strokes = [
  'M462 61 C360 18 244 47 258 151 S462 248 495 148 C517 68 424 26 341 47',
  'M682 260 C600 286 518 228 488 167',
  'M482 203 L488 167 522 182',
]
const beats = [0.42, 3.33, 4.52, 5.12]
function trace(t: number) {
  const end = beats.findIndex((at) => t < at)
  const current = end === -1 ? strokes.length - 1 : Math.max(0, end - 1)
  const k = clamp((t - beats[current]) / (beats[current + 1] - beats[current]))
  return {
    current,
    fraction: (1 - Math.cos(clamp(k / 0.76) * Math.PI)) * 0.5,
    link: glide((k - 0.76) / 0.24),
  }
}
export function Sketch({ time: t }: { time: number }) {
  const { current, fraction, link } = trace(t)
  const paths = React.useRef<Array<SVGPathElement | null>>([])
  const pen = React.useRef<SVGImageElement>(null)
  const turn = travel(t, 6.68, 1.32)
  const zoom = travel(t, 0.2, 5.9)
  React.useLayoutEffect(() => {
    const path = paths.current[current]
    if (!path || !pen.current) return
    const point = path.getPointAtLength(path.getTotalLength() * fraction)
    const next = paths.current[current + 1]?.getPointAtLength(0) ?? point
    const sail = travel(t, 5, 1.7)
    const x = point.x + (next.x - point.x) * link + 105 * sail
    const y = point.y + (next.y - point.y) * link - Math.sin(Math.PI * link) * 20 - 35 * sail
    pen.current.setAttribute('transform', `translate(${x} ${y})`)
  }, [current, fraction, link, t])
  return (
    <Desktop kind="sketch">
      <div
        className="book"
        style={{
          transform: `scale(${1 + 0.036 * (zoom - turn)})`,
        }}
      >
        <svg viewBox="0 0 760 380">
          <image
            href={harbor}
            width="760"
            height="380"
            preserveAspectRatio="xMidYMid slice"
            className="harbor"
          />
          <rect width="760" height="380" fill="#e490ae" style={{ mixBlendMode: 'color' }} />
          <g opacity={1 - turn}>
            {strokes.map((path, i) => (
              <path
                key={i}
                ref={(node) => {
                  paths.current[i] = node
                }}
                d={path}
                fill="none"
                stroke="#ffcee1"
                strokeWidth={8}
                pathLength="1"
                strokeDasharray="1"
                strokeDashoffset={1 - (i < current ? 1 : i === current ? fraction : 0)}
              />
            ))}
            <image
              opacity={(1 - turn) * travel(t, 0, 0.38)}
              href={pointer}
              ref={pen}
              width="64"
              height="64"
              x="-14"
              y="-7"
            />
          </g>
        </svg>
      </div>
      <Voice text="Circle the boat" next="Add an arrow" progress={travel(t, 2.81, 0.73) - turn} />
    </Desktop>
  )
}

const lines = ['Meet me at the marina', 'before sunset.', 'I’ll bring the camera.']
export function Dictation({ time: t }: { time: number }) {
  const active = travel(t, 0.25, 0.92) - travel(t, 5.72, 0.85)
  const clear = travel(t, 6.78, 1.22)
  const appear = travel(t, 0.53, 1.3)
  const words = appear - clear
  return (
    <Desktop kind="dictation">
      <div
        className="letter"
        style={{ transform: `translateY(${(1 - words) * 2}cqw) rotate(${(words - 1) * 1.7}deg)` }}
      >
        <div className="attachment">
          <img src={sail} alt="" />
        </div>
        <div className="address">
          To <span>Maya Chen</span>
        </div>
        <div
          className="writing"
          style={{ opacity: 1 - clear, transform: `translateY(${-clear * 7}cqw)` }}
        >
          {lines.map((line, i) => (
            <div key={line}>
              {line.split(' ').map((word, j) => {
                const reveal = travel(t, [1.05, 2.95, 3.99][i] + j * 0.355, 0.68)
                return (
                  <span
                    key={j}
                    style={{ opacity: reveal, transform: `translate3d(0,${(1 - reveal) * 1.8}cqw,0)` }}
                  >
                    {word}{' '}
                  </span>
                )
              })}
            </div>
          ))}
        </div>
        <div className="meter">
          {Array.from({ length: 23 }, (_, i) => (
            <i
              key={i}
              style={{
                transform: `scaleY(${1 + active * (1 + Math.sin(i * 4 + t * 9)) * (1.1 + Math.cos(i * 0.6 - t * 5)) * 2.2})`,
              }}
            />
          ))}
        </div>
      </div>
      <Voice text="Start dictation" next="Stop dictation" progress={travel(t, 5.35, 0.85) - clear} />
    </Desktop>
  )
}
