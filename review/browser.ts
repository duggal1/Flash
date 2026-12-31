import { chromium, type Browser, type BrowserContext, type Page } from 'playwright-core'
import { compare, exportEvidence, readRecord, type Finding } from './evidence.js'
import { id, Missing, type Observation, type Step } from './contract.js'
import { origin, serve, verifyIdentity, type Run } from './preview.js'

export const chrome = '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'

type Blank = { context: BrowserContext; page: Page }

async function blank(browser: Browser): Promise<Blank> {
  const context = await browser.newContext({
    serviceWorkers: 'block',
    acceptDownloads: true,
    permissions: [],
  })
  try {
    context.setDefaultTimeout(3500)
    return { context, page: await context.newPage() }
  } catch (e) {
    await context.close().catch(() => undefined)
    throw e
  }
}

export class BrowserPool {
  private started?: Promise<Browser>
  private idle?: { browser: Browser; blank: Promise<Blank> }

  // Build one unused context during inference. A page is never returned to the pool.
  async prepare(): Promise<void> {
    const browser = await this.ready()
    if (!this.started || !browser.isConnected()) return
    if (this.idle?.browser === browser) {
      await this.idle.blank
      return
    }
    const reserved = { browser, blank: blank(browser) }
    this.idle = reserved
    try {
      await reserved.blank
    } catch (e) {
      if (this.idle === reserved) this.idle = undefined
      throw e
    }
  }

  private take(browser: Browser): Promise<Blank> {
    if (this.idle?.browser !== browser) return blank(browser)
    const promise = this.idle.blank
    this.idle = undefined
    return promise
  }

  ready(): Promise<Browser> {
    if (this.started) return this.started
    const launching = chromium.launch({
      executablePath: chrome,
      headless: true,
      chromiumSandbox: true,
      timeout: 12000,
      args: [
        '--mute-audio',
        '--disable-background-networking',
        '--disable-extensions',
        '--disable-sync',
        '--proxy-server=http://127.0.0.1:1',
        '--proxy-bypass-list=<-loopback>',
        '--force-webrtc-ip-handling-policy=disable_non_proxied_udp',
        '--disable-features=Translate',
      ],
    })
    this.started = launching
    const forget = () => {
      if (this.started === launching) {
        this.started = undefined
        this.idle = undefined
      }
    }
    void launching.then((browser) => browser.once('disconnected', forget), forget)
    return launching
  }

  async close(): Promise<void> {
    const started = this.started
    this.started = undefined
    this.idle = undefined
    if (started) await started.then((browser) => browser.close()).catch(() => undefined)
  }

  async check(run: Run, reconcile: boolean): Promise<Finding[]> {
    const { steps, expect } = run.target.check
    if (reconcile && expect.every((o) => o.kind === 'record')) {
      await verifyIdentity(run)
      const reads = new Map<string, Promise<unknown>>()
      const items = await Promise.all(
        run.target.check.expect.map((o) => {
          if (o.kind !== 'record') throw new Missing('No readback available.')
          return readRecord(run, o, reads)
        }),
      )
      await verifyIdentity(run)
      return items
    }
    const reopen = steps
      .slice()
      .reverse()
      .find((s) => s.op === 'reopen')
    if (
      reconcile &&
      (!reopen || expect.some((o) => o.kind === 'csv') || !expect.some((o) => o.kind === 'record'))
    )
      throw new Missing('Cannot reconcile without a read-only view and saved records.')
    const [browser] = await Promise.all([this.ready(), verifyIdentity(run)])
    const page = new Visit(run, () => this.take(browser))
    if (!reconcile && reopen) {
      // Prepare the second independent context while interacting with the first.
      return page.inspect(steps, () => {
        void this.prepare().catch(() => undefined)
      })
    }
    return page.inspect(reconcile && reopen ? [reopen] : steps)
  }
}

class Visit {
  private context?: BrowserContext
  private page?: Page
  private fault?: Error
  private selected: string[] = []
  private file?: Buffer
  private writing?: string
  private readonly reads = new Map<string, Promise<unknown>>()

  constructor(
    private readonly run: Run,
    private readonly take: () => Promise<Blank>,
  ) {}

  private guard(): void {
    this.run.signal.throwIfAborted()
    if (this.fault) throw this.fault
  }

  private async start(): Promise<Page> {
    await this.context?.close()
    this.guard()
    const { context, page } = await this.take()
    this.context = context
    this.guard()
    await context.route('**/*', async (route) => {
      try {
        this.guard()
        const req = route.request()
        if (req.method() === 'POST') {
          if (!this.writing || req.url() !== origin(this.run) + this.writing)
            throw new Missing('The preview tried an unrequested write.')
          this.writing = undefined
        }
        await serve(this.run, route)
      } catch (e) {
        this.fault ??= e instanceof Missing ? e : new Missing('A preview request was interrupted.')
        await route.abort().catch(() => undefined)
        void context.close().catch(() => undefined)
      }
    })
    await context.routeWebSocket('**/*', (ws) => {
      this.fault = new Missing('The preview tried to open a socket.')
      ws.close()
      void context.close().catch(() => undefined)
    })
    context.on('page', (other) => {
      if (other !== page) {
        this.fault = new Missing('The preview opened an unexpected window.')
        void other.close().catch(() => undefined)
      }
    })
    this.page = page
    return page
  }

  private async step(s: Step, page: Page): Promise<void> {
    this.guard()
    if (s.op === 'open' || s.op === 'reopen') {
      const response = await page.goto(origin(this.run) + s.path, {
        waitUntil: 'domcontentloaded',
        timeout: 0,
      })
      if (!response?.ok() || response.url() !== origin(this.run) + s.path)
        throw new Missing('The preview did not open the requested page.')
      return
    }
    const target = page.locator(s.selector)
    switch (s.op) {
      case 'wait':
        return target.waitFor({ state: 'visible' })
      case 'fill':
        return target.fill(s.value)
      case 'click':
        if (s.response) {
          await target.click({ trial: true })
          this.guard()
          this.writing = s.response
          await Promise.all([
            page.waitForResponse(
              (r) => r.url() === origin(this.run) + s.response && r.request().method() === 'POST',
              { timeout: 0 },
            ),
            target.click({ timeout: 0 }),
          ])
          this.guard()
          return
        }
        return target.click()
      case 'check':
        await target.setChecked(s.checked)
        if (s.capture) {
          if (!s.checked || !(await target.isChecked()))
            throw new Missing('Could not verify a selected row.')
          this.selected.push(id.parse(await target.getAttribute(s.capture)))
        }
        return
      case 'download': {
        const [download] = await Promise.all([
          page.waitForEvent('download', { timeout: 0 }).catch(() => {
            throw new Missing('No download arrived.')
          }),
          target.click({ timeout: 0 }),
        ])
        const stream = await download.createReadStream()
        let bytes = 0
        const chunks: Buffer[] = []
        for await (const chunk of stream) {
          if (!Buffer.isBuffer(chunk)) throw new Missing('Invalid file.')
          bytes += chunk.length
          if (bytes > 4 * 1024 * 1024) throw new Missing('File too large to check.')
          chunks.push(chunk)
        }
        if (await download.failure()) throw new Missing('Download failed.')
        this.file = Buffer.concat(chunks)
        await download.delete()
        return
      }
    }
  }

  private async observe(o: Observation): Promise<Finding> {
    this.guard()
    if (o.kind === 'record') return readRecord(this.run, o, this.reads)
    if (o.kind === 'csv') return exportEvidence(o, this.selected, this.file)
    if (!this.page) throw new Missing('Preview unavailable.')
    const target = this.page.locator(o.selector)
    await target.waitFor({ state: 'visible' })
    if (o.kind === 'checked') return compare(o, await target.isChecked())
    return compare(o, o.kind === 'text' ? await target.innerText() : await target.inputValue())
  }

  async inspect(steps: Step[], ahead?: () => void): Promise<Finding[]> {
    const close = () => {
      void this.context?.close().catch(() => undefined)
    }
    this.run.signal.addEventListener('abort', close, { once: true })
    try {
      for (const [index, step] of steps.entries()) {
        this.guard()
        // Creating an isolated tab and closing the previous one are subject
        // to the visit cap, not the preview's response deadline.
        const page = step.op === 'reopen' || !this.page ? await this.start() : this.page
        const limited =
          step.op === 'open' ||
          step.op === 'reopen' ||
          step.op === 'download' ||
          (step.op === 'click' && step.response)
        const clear = limited
          ? this.run.interruptions.deadline(3500, () => {
              this.fault ??= new Missing(
                step.op === 'download' ? 'No download arrived.' : 'The preview did not respond in time.',
              )
              close()
            })
          : undefined
        try {
          await this.step(step, page)
        } finally {
          clear?.()
        }
        if (index === 0) ahead?.()
      }
      const observed = await Promise.all(this.run.target.check.expect.map((o) => this.observe(o)))
      this.guard()
      await verifyIdentity(this.run)
      this.guard()
      return observed
    } catch (e) {
      throw this.fault ?? e
    } finally {
      this.run.signal.removeEventListener('abort', close)
      await this.context?.close().catch(() => undefined)
    }
  }
}
