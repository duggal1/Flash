import { once, EventEmitter } from 'node:events'

/**
 * The first recognized words reserve time for a possible correction. Reads may
 * finish while the person speaks. No new write can pass until the planner's
 * decision has committed. Each visit still has an independent wall-clock cap.
 */
export class Interruptions {
  private readonly holds = new Set<number>()
  private readonly events = new EventEmitter().setMaxListeners(0)
  private since?: number
  private pausedMs = 0
  private changes = 0

  get pending() {
    return this.holds.size > 0
  }
  get generation() {
    return this.changes
  }

  hold(id: number) {
    if (!this.pending) {
      this.since = performance.now()
      this.changes++
    }
    this.holds.add(id)
  }

  resume(id: number) {
    if (!this.holds.delete(id) || this.pending) return
    this.pausedMs += performance.now() - (this.since ?? performance.now())
    this.since = undefined
    this.events.emit('ready')
  }

  async wait(signal: AbortSignal) {
    while (this.pending) {
      signal.throwIfAborted()
      await once(this.events, 'ready', { signal })
    }
    signal.throwIfAborted()
  }

  private activeMs() {
    return (this.since ?? performance.now()) - this.pausedMs
  }

  // Deduct intervals spent waiting for input only from short network timeouts.
  deadline(ms: number, expire: () => void): () => void {
    const due = this.activeMs() + ms
    let timer: ReturnType<typeof setTimeout> | undefined
    const check = () => {
      const remaining = due - this.activeMs()
      if (remaining <= 0) expire()
      else if (this.pending) this.events.once('ready', check)
      else timer = setTimeout(check, Math.ceil(remaining))
    }
    check()
    return () => {
      if (timer) clearTimeout(timer)
      this.events.off('ready', check)
    }
  }
}
