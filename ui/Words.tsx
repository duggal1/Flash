import { useEffect, useRef } from 'react'

const ease = 'cubic-bezier(.22, 1, .36, 1)'
const clear = { opacity: 1, filter: 'blur(0px)', transform: 'none' }
const mist = (y: string) => ({ opacity: 0, filter: 'blur(20px)', transform: `translateY(${y})` })

/** Words condense out of blur and evaporate back into it. Unchanged words never move. */
export function Words({ text, motion = true, as: Tag = 'p', className = '' }: {
  text: string
  motion?: boolean
  as?: 'h1' | 'p'
  className?: string
}) {
  const box = useRef<HTMLElement>(null)
  const shown = useRef<{ word: string; el: HTMLElement }[]>([])
  useEffect(() => {
    const root = box.current
    if (!root) return
    const still = !motion || matchMedia('(prefers-reduced-motion: reduce)').matches
    const next = text.split(/\s+/).filter(Boolean)
    let same = 0
    while (same < shown.current.length && shown.current[same].word === next[same]) same++
    const gone = shown.current.splice(same)
    // A word that leaves is lifted out of the line first, so its replacement can arrive in its place.
    const spots = gone.map(({ el }) => [el.offsetLeft, el.offsetTop])
    gone.forEach(({ el }, i) => {
      if (still) return el.remove()
      Object.assign(el.style, { position: 'absolute', left: spots[i][0] + 'px', top: spots[i][1] + 'px' })
      const out = el.animate([clear, mist('-.16em')], { duration: 300, delay: i * 18, easing: ease, fill: 'both' })
      out.finished.then(() => el.remove(), () => el.remove())
    })
    next.slice(same).forEach((word, i) => {
      const el = document.createElement('span')
      el.className = 'w'
      el.textContent = word + ' '
      root.append(el)
      shown.current.push({ word, el })
      if (!still) {
        const delay = (gone.length ? 110 : 0) + Math.min(i * 48, 900)
        el.animate([mist('.16em'), clear], { duration: 560, delay, easing: ease, fill: 'backwards' })
      }
    })
  }, [text, motion])
  return (
    <Tag ref={box as never} className={'words ' + className} style={{ position: 'relative' }} aria-label={text} role={Tag === 'p' ? 'status' : undefined} />
  )
}
