import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { Workspace } from '../review/workspace'

type Snapshot = ReturnType<Workspace['snapshot']>
type Event = { kind: string; value: unknown; id: number }
export const review = (operation: string, request?: string) =>
  invoke<Snapshot | null>('review_action', { operation, request })

export function Reviews({ close }: { close: () => void }) {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null)
  const [request, setRequest] = useState('')
  const [message, setMessage] = useState('')
  const [error, setError] = useState('')
  const [clear, setClear] = useState(false)
  const [sending, setSending] = useState(false)
  const latest = useRef(0)
  const checks = useRef(new Map<string, HTMLDetailsElement>())
  const reveal = useRef<string | null>(null)
  useEffect(() => {
    const key = reveal.current
    if (!snapshot || !key) return
    reveal.current = null
    const item = checks.current.get(key)
    if (item) {
      item.open = true
      item.scrollIntoView({ block: 'nearest' })
    }
  }, [snapshot])
  const fetchId = useRef(0)
  const refresh = useCallback(async () => {
    const token = ++fetchId.current
    try {
      const state = await review('snapshot')
      if (token === fetchId.current) {
        setSnapshot(state)
        if (!state) close()
      }
    } catch (e) {
      if (token === fetchId.current) {
        setSnapshot(null)
        setError(String(e))
      }
    }
  }, [])
  useEffect(() => {
    const off = listen<Event>('flash', ({ payload: { kind, value, id } }) => {
      if (kind === 'begin') {
        latest.current = id
        setError('')
        setMessage('Planning…')
      }
      if (id === latest.current) {
        if (kind === 'error') {
          setMessage('')
          setError(String(value))
        }
        if (kind === 'review_started' && value && typeof value === 'object' && 'text' in value)
          setMessage(String(value.text))
        if (kind === 'end' && value === 'Stopped') setMessage('Stopped')
        if (kind === 'review_result' && value && typeof value === 'object' && 'text' in value) {
          setMessage(String(value.text))
          if ('reveal' in value && typeof value.reveal === 'string') reveal.current = value.reveal
        }
      }
      if (['review_observed', 'review_result', 'review_started', 'end', 'error'].includes(kind))
        void refresh()
    })
    void refresh()
    const visible = () => {
      if (!document.hidden) void refresh()
    }
    window.addEventListener('focus', visible)
    return () => {
      window.removeEventListener('focus', visible)
      void off.then((dispose) => dispose())
    }
  }, [refresh])

  async function act(operation: string) {
    if (operation === 'ask') {
      if (sending || !request.trim()) return
      setSending(true)
    }
    setError('')
    try {
      if (operation === 'snapshot') return await refresh()
      await review(operation, operation === 'ask' ? request : undefined)
      if (operation === 'close') return close()
      if (operation === 'ask') setRequest((current) => (current === request ? '' : current))
      if (operation === 'clear') {
        setMessage('Evidence cleared.')
        setClear(false)
      }
      await refresh()
    } catch (e) {
      setError(String(e))
    } finally {
      if (operation === 'ask') setSending(false)
    }
  }

  return (
    <main className="glass reviews">
      <div className="drag" data-tauri-drag-region />
      <div className="row">
        <span>Review</span>
        <button className="btn" onClick={() => void act('close')}>
          Close review
        </button>
      </div>
      <p className="note">
        Voice and text control these local checks only. Close review to control your Mac again.
      </p>
      <section className="history" aria-label="Project checks">
        <div className="row">
          <strong>{snapshot?.project}</strong>
          <button className="btn bare" onClick={() => void act('snapshot')}>
            Refresh
          </button>
        </div>
        {snapshot?.checks.map((check) => (
          <details
            key={check.key}
            ref={(node) => {
              if (node) checks.current.set(check.key, node)
              else checks.current.delete(check.key)
            }}
          >
            <summary>
              {check.title} · {check.outcome}
              {snapshot.saved.includes(check.key) && ' · saved'}
              <small>
                {check.build} · {check.key}
              </small>
            </summary>
            <p>{check.goal}</p>
            <small>
              Profile {check.profile} · Fixture {check.fixture}
            </small>
            {check.at && (
              <small>
                Build {check.observedBuild} · Result {check.version} ·{' '}
                {new Date(check.at).toLocaleString()}
              </small>
            )}
            {!check.evidence.length && <small>Checks {check.methods.join(', ')}</small>}
            {check.note && <p>{check.note}</p>}
            {check.evidence.map((item) => (
              <div key={item.label}>
                <p>
                  {item.label} · {item.detail}
                </p>
                {item.counts && item.rows && (
                  <table aria-label={item.label}>
                    <thead>
                      <tr>
                        <th>ID</th>
                        <th>Selected</th>
                        <th>In file</th>
                      </tr>
                    </thead>
                    <tbody>
                      {item.rows.map((row) => (
                        <tr key={row.id}>
                          <th scope="row">{row.id}</th>
                          <td>{row.selected}</td>
                          <td>
                            {row.selected === row.downloaded ? (
                              row.downloaded
                            ) : (
                              <strong>{row.downloaded}</strong>
                            )}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                    <tfoot>
                      <tr>
                        <th scope="row">Total</th>
                        <td>{item.counts.selected}</td>
                        <td>{item.counts.downloaded}</td>
                      </tr>
                    </tfoot>
                  </table>
                )}
                {item.counts && <small>Up to 12 selected IDs shown. Differences first.</small>}
              </div>
            ))}
            {check.outcome === 'failed' && <small>Finding · {check.delivery}</small>}
          </details>
        ))}
        {snapshot && (
          <button className="btn bare" onClick={() => (clear ? void act('clear') : setClear(true))}>
            {clear ? 'Permanently erase these results?' : 'Clear review history'}
          </button>
        )}
        {clear && (
          <button className="btn bare" onClick={() => setClear(false)}>
            Cancel
          </button>
        )}
      </section>
      <p role="status">{error || message}</p>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          void act('ask')
        }}
      >
        <textarea
          aria-label="Review request"
          className="say"
          value={request}
          maxLength={2000}
          placeholder="What should Flash check?"
          onChange={(event) => setRequest(event.target.value)}
          onKeyDown={(event) => {
            if (
              event.key === 'Enter' &&
              !event.shiftKey &&
              !event.nativeEvent.isComposing &&
              request.trim()
            ) {
              event.preventDefault()
              void act('ask')
            }
          }}
        />
        <div className="row">
          <button className="btn" type="button" onClick={() => void act('stop')}>
            Stop
          </button>
          <button className="btn" disabled={sending || !request.trim()}>
            Ask Flash
          </button>
        </div>
      </form>
    </main>
  )
}
