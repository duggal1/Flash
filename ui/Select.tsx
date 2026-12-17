import React, { useEffect, useId, useLayoutEffect, useRef, useState } from 'react'

export type Option = { id: string; name: string; swatch?: string }

/** A glass dropdown. The list pours open from the button, and a liquid highlight slides to the
 * option under the pointer or the keyboard. Works fully with the keyboard and screen readers. */
export function Select({ label, value, options, onChange, width = 168 }: {
  label: string
  value: string
  options: Option[]
  onChange: (id: string) => void
  width?: number
}) {
  const [open, setOpen] = useState(false)
  const [active, setActive] = useState(() => Math.max(0, options.findIndex((o) => o.id === value)))
  const [blob, setBlob] = useState({ top: 0, height: 0 })
  const root = useRef<HTMLDivElement>(null)
  const list = useRef<HTMLUListElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const id = useId()
  const current = options.find((o) => o.id === value) ?? options[0]

  const close = (focus = true) => {
    setOpen(false)
    if (focus) button.current?.focus()
  }
  const choose = (i: number) => {
    onChange(options[i].id)
    close()
  }
  const show = () => {
    setActive(Math.max(0, options.findIndex((o) => o.id === value)))
    setOpen(true)
  }

  // Clicking anywhere else closes it.
  useEffect(() => {
    if (!open) return
    const away = (e: PointerEvent) => !root.current?.contains(e.target as Node) && close(false)
    addEventListener('pointerdown', away)
    return () => removeEventListener('pointerdown', away)
  }, [open])
  // The highlight flows to the active option.
  useLayoutEffect(() => {
    const item = list.current?.children[active] as HTMLElement | undefined
    if (open && item) {
      setBlob({ top: item.offsetTop, height: item.offsetHeight })
      list.current?.focus()
    }
  }, [open, active])

  const keys = (e: React.KeyboardEvent) => {
    const move = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!open) {
      if (move || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault()
        show()
      }
      return
    }
    if (move) {
      e.preventDefault()
      setActive((a) => (a + move + options.length) % options.length)
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault()
      setActive(e.key === 'Home' ? 0 : options.length - 1)
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      choose(active)
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault()
      close()
    } else if (e.key.length === 1) {
      const at = options.findIndex((o) => o.name.toLowerCase().startsWith(e.key.toLowerCase()))
      if (at >= 0) setActive(at)
    }
  }

  return (
    <div className={`select${open ? ' open' : ''}`} ref={root} style={{ width }} onKeyDown={keys}>
      <button
        ref={button}
        type="button"
        className="select-face"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={id}
        aria-label={`${label}: ${current?.name}`}
        onClick={() => (open ? close() : show())}
      >
        {current?.swatch && <i className="dot" style={{ '--c': current.swatch } as React.CSSProperties} aria-hidden="true" />}
        <span>{current?.name}</span>
        <b className="chev" aria-hidden="true" />
      </button>
      {open && (
        <ul
          ref={list}
          id={id}
          role="listbox"
          tabIndex={-1}
          aria-label={label}
          aria-activedescendant={`${id}-${active}`}
          className="select-list"
        >
          {options.map((o, i) => (
            <li
              key={o.id}
              id={`${id}-${i}`}
              role="option"
              aria-selected={o.id === value}
              className={i === active ? 'on' : ''}
              style={{ '--i': i } as React.CSSProperties}
              onPointerEnter={() => setActive(i)}
              onClick={() => choose(i)}
            >
              {o.swatch && <i className="dot" style={{ '--c': o.swatch } as React.CSSProperties} aria-hidden="true" />}
              <span>{o.name}</span>
              {o.id === value && <em className="tick" aria-hidden="true" />}
            </li>
          ))}
          <i className="blob" aria-hidden="true" style={{ transform: `translateY(${blob.top}px)`, height: blob.height }} />
        </ul>
      )}
    </div>
  )
}
