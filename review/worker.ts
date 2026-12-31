import { realpathSync, existsSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { z } from 'zod'
import { chrome } from './browser.js'
import { Workspace } from './workspace.js'

const input = z.strictObject({
  id: z.number().int().positive(),
  task: z.number().int().nonnegative(),
  op: z.enum([
    'open',
    'ready',
    'report',
    'context',
    'snapshot',
    'execute',
    'hold',
    'resume',
    'cancel',
    'clear',
    'close',
  ]),
  decision: z.unknown().optional(),
})
function send(value: unknown) {
  process.stdout.write(JSON.stringify(value) + '\n')
}
function failure(e: unknown) {
  if (e instanceof z.ZodError) return 'Invalid review plan. Nothing was dispatched.'
  if (e instanceof Error && e.message.length < 128 && !/[\r\n\\/]/.test(e.message)) return e.message
  return 'Review unavailable. Check the local preview and Chrome installation.'
}

let workspace: Workspace
try {
  if (!existsSync(chrome)) throw Error('Review requires Google Chrome in Applications.')
  workspace = new Workspace(
    realpathSync(process.argv[2] ?? ''),
    realpathSync(process.argv[3] ?? ''),
    (task, event, value) => send({ task, event, value }),
  )
} catch (e) {
  send({ error: failure(e) })
  process.exit(1)
}
const lines = createInterface({ input: process.stdin })
async function dispatch(message: z.infer<typeof input>) {
  switch (message.op) {
    case 'open':
      void workspace.ready().catch(() => undefined)
      return workspace.snapshot()
    case 'report':
      return workspace.report(message.decision)
    case 'ready':
      await workspace.ready()
      return workspace.snapshot()
    case 'snapshot':
      return workspace.snapshot()
    case 'context':
      void workspace.ready().catch(() => undefined)
      return workspace.prepare()
    case 'hold':
      workspace.interruptions.hold(message.task)
      return true
    case 'resume':
      workspace.interruptions.resume(message.task)
      return true
    case 'execute':
      try {
        return workspace.apply(message.task, message.decision)
      } finally {
        // apply installs replacements and cancels old jobs synchronously.
        workspace.interruptions.resume(message.task)
      }
    case 'cancel':
      workspace.cancel(message.task || undefined)
      return true
    case 'clear':
      workspace.clear()
      return true
    case 'close':
      await workspace.close()
      return true
  }
}
lines.on('line', (line) => {
  try {
    const m = input.parse(JSON.parse(line))
    void dispatch(m).then(
      (value) => send({ id: m.id, value }),
      (e) => send({ id: m.id, error: failure(e) }),
    )
  } catch {
    send({ error: 'Invalid review transport message.' })
  }
})
lines.once('close', () => {
  void workspace.close().finally(() => process.exit())
})
