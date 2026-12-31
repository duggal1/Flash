/** Bound the total number of concurrent browser visits across all spoken requests. */
export class Slots {
  private waiting: Array<() => void> = []
  constructor(private available: number) {}
  async use<T>(work: () => Promise<T>): Promise<T> {
    if (this.available) this.available--
    else await new Promise<void>((resolve) => this.waiting.push(resolve))
    try {
      return await work()
    } finally {
      const next = this.waiting.shift()
      if (next) next()
      else this.available++
    }
  }
}
