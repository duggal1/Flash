import assert from 'node:assert/strict'
import { readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import test from 'node:test'
import { BrowserPool } from '../../review/browser.js'
import { Workspace } from '../../review/workspace.js'
import { fixture } from './fixture.js'

// Exercise the shipping settings build and real evidence. Stub only Tauri IPC.
test('Settings enters review, inspects rows, asks, stops, clears and leaves', async () => {
  const f = await fixture(0, [{ id: 'candidate', mode: 'duplicate' }])
  const pool = new BrowserPool()
  const workspace = new Workspace(f.root, f.folder, () => {})
  const errors: string[] = []
  let opened = false,
    stops = 0
  const requests: unknown[] = []
  try {
    const page = await (
      await pool.ready()
    ).newPage({ viewport: { width: 400, height: 720 }, serviceWorkers: 'block' })
    page.setDefaultTimeout(5000)
    page.on('pageerror', (error) => errors.push(error.message))
    await page.route('**/*', async (route) => {
      const url = new URL(route.request().url())
      if (url.origin !== 'http://settings.test') return route.abort()
      const path = url.pathname === '/' ? 'index.html' : url.pathname.slice(1)
      if (!/^(index\.html|logo\.svg|assets\/[\w.-]+)$/.test(path)) return route.abort()
      return route.fulfill({ path: join('dist', path) })
    })
    await page.exposeFunction('reviewIPC', async (operation: string, request?: string) => {
      if (operation === 'open') opened = true
      if (operation === 'close') opened = false
      if (operation === 'stop') {
        stops++
        workspace.cancel()
      }
      if (operation === 'clear') workspace.clear()
      if (operation === 'ask') {
        requests.push(request)
        const op = requests.length === 1 ? 'run' : 'status'
        return workspace.execute(requests.length, { op, checks: ['candidate/export'] })
      }
      return opened ? workspace.snapshot() : null
    })
    await page.addInitScript(() => {
      localStorage.setItem('flash.ready', 'true')
      const handlers = new Map<number, (event: unknown) => void>()
      const listeners = new Map<number, string>()
      let id = 0
      const fire = (kind: string, value: unknown) => {
        for (const [n, name] of listeners)
          if (name === 'flash') handlers.get(n)?.({ payload: { kind, id: 1, value } })
      }
      const ipc = {
        transformCallback(callback: (event: unknown) => void) {
          handlers.set(++id, callback)
          return id
        },
        async invoke(command: string, args: Record<string, unknown> = {}) {
          if (command === 'plugin:event|listen') {
            listeners.set(Number(args.handler), String(args.event))
            return args.handler
          }
          if (command === 'current_planner') return 'gpt-6.1-terra'
          if (command === 'boot')
            return { access: true, screen: true, mic: true, all: true, placed: true }
          if (command === 'choose') return 'a-long-project-folder-with-several-identical-looking-checks'
          if (command === 'review_action') {
            const call: unknown = Reflect.get(window, 'reviewIPC')
            if (typeof call !== 'function') throw Error('Missing review bridge')
            if (args.operation === 'ask') fire('begin', { review_mode: true })
            const result: unknown = await call(args.operation, args.request)
            if (args.operation === 'ask') {
              fire('review_result', result)
              fire('end', 'Checked')
            }
            return result
          }
          return false
        },
      }
      Object.defineProperty(window, 'isTauri', { value: true })
      Object.defineProperty(window, '__TAURI_INTERNALS__', { value: ipc })
      Object.defineProperty(window, '__TAURI_EVENT_PLUGIN_INTERNALS__', {
        value: {
          unregisterListener(_event: string, n: number) {
            listeners.delete(n)
            handlers.delete(n)
          },
        },
      })
    })
    await page.goto('http://settings.test/')
    const button = (name: string) => page.getByRole('button', { name, exact: true })
    await button('Choose').click()
    await button('Review').click()
    const box = page.getByRole('textbox', { name: 'Review request' })
    await box.fill('Check the invoice export.')
    await box.press('Enter')
    await page.getByText('Invoice export · failed', { exact: false }).first().waitFor()
    assert.deepEqual(requests, ['Check the invoice export.'])
    assert.equal(await box.inputValue(), '')
    assert.ok(
      !(await page
        .locator('details')
        .first()
        .evaluate((d) => d.hasAttribute('open'))),
    )
    await box.fill('Show me that export finding.')
    await button('Ask Flash').click()
    await page.getByRole('table', { name: 'Invoice IDs' }).waitFor()
    const rows = await page
      .locator('tbody tr')
      .evaluateAll((nodes) => nodes.map((n) => Array.from(n.children, (c) => c.textContent)))
    assert.ok(rows.some((r) => r.join('/') === '42/1/0'))
    assert.ok(rows.some((r) => r.join('/') === '17/1/2'))
    for (const width of [350, 400, 480]) {
      await page.setViewportSize({ width, height: 720 })
      assert.equal(
        await page
          .locator('main')
          .evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight),
        true,
      )
      for (const element of [box, button('Close review'), button('Stop'), button('Ask Flash')]) {
        const rect = await element.boundingBox()
        assert.ok(
          rect &&
            rect.y >= 0 &&
            rect.x >= 0 &&
            rect.x + rect.width <= width &&
            rect.y + rect.height <= 720,
        )
      }
    }
    await button('Stop').click()
    await button('Clear review history').click()
    await button('Cancel').click()
    assert.equal(workspace.snapshot().checks[0]?.outcome, 'failed')
    await button('Clear review history').click()
    await button('Permanently erase these results?').click()
    await page.getByText('Evidence cleared.').waitFor()
    assert.equal(workspace.snapshot().checks[0]?.outcome, 'unchecked')
    await button('Close review').click()
    await button('Review').waitFor()
    assert.equal(stops, 1)
    assert.equal(opened, false)
    assert.deepEqual(errors, [])
    assert.ok(readFileSync(join(f.folder, 'flash.review.json'), 'utf8').length)
  } finally {
    await workspace.close()
    await pool.close()
    f.stop()
    rmSync(f.root, { force: true, recursive: true })
  }
})
