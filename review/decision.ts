import { z } from 'zod'
import { digest, key, type Target } from './contract.js'
import type { Ledger } from './ledger.js'

const keys = z
  .array(z.string().min(1).max(161))
  .max(12)
  .refine((a) => new Set(a).size === a.length)
export const decision = z
  .strictObject({
    op: z.enum([
      'run',
      'stop',
      'recover',
      'status',
      'changed',
      'repeat',
      'save',
      'deliver',
      'unsupported',
      'leave',
    ]),
    checks: keys.default([]),
    replace: keys.default([]),
    failuresOnly: z.boolean().optional(),
    append: z.boolean().optional(),
    save: z.enum(['append', 'replace']).optional(),
  })
  .superRefine((d, ctx) => {
    const invalid = (message: string) => ctx.addIssue({ code: 'custom', message })
    if (d.op !== 'run' && d.replace.length) invalid('Only new checks have replacements.')
    if (d.op !== 'run' && d.save !== undefined) invalid('Only new checks can save a selection this way.')
    if (d.op !== 'save' && d.append !== undefined) invalid('Only saved examples can be extended.')
    if (['unsupported', 'leave'].includes(d.op) && d.checks.length)
      invalid('Unexpected check selection.')
    if (['run', 'deliver', 'recover'].includes(d.op) && !d.checks.length)
      invalid('Specify the checks to run.')
    if (d.op === 'deliver' && d.checks.length !== 1) invalid('Select one finding.')
    if (
      d.failuresOnly !== undefined &&
      !['status', 'run', 'changed', 'repeat', 'recover'].includes(d.op)
    )
      invalid('This decision cannot change reporting preferences.')
  })

export type Decision = z.infer<typeof decision>

// Resolve only the planner's structured selection. Nothing here examines words.
function selectionFor(d: Decision, ledger: Ledger, catalog: ReadonlyMap<string, Target>): string[] {
  if (d.checks.length) return d.checks
  switch (d.op) {
    case 'repeat':
      return ledger.data.saved.map((s) => s.key)
    case 'save':
      return ledger.data.last
    case 'changed':
    case 'status':
    case 'stop':
      return Array.from(catalog.keys()).filter((name) => {
        const row = ledger.latest(name)
        return row && !row.retired
      })
    default:
      return []
  }
}

export function selectChecks(
  d: Decision,
  ledger: Ledger,
  catalog: ReadonlyMap<string, Target>,
  need: (key: string) => Target,
) {
  const state = ledger.data
  const selection = selectionFor(d, ledger, catalog)
  if (!selection.length && d.op !== 'status') throw Error('No matching review was available.')
  if (selection.length > 12 && d.op !== 'stop') throw Error('Select up to twelve checks at once.')
  const selected = selection.map((name) => need(name))
  if (
    d.op === 'repeat' &&
    selected.some(
      (t) => !state.saved.some((saved) => saved.key === key(t) && saved.example === digest(t.check)),
    )
  )
    throw Error('A saved example changed. Review its current definition before running it.')
  for (const name of d.replace) {
    need(name)
    const row = ledger.latest(name)
    if (!row || row.retired) throw Error('No previous check to replace.')
    if (
      row.attempted &&
      (row.outcome === 'unknown' || row.outcome === 'running') &&
      selection.includes(name)
    )
      throw Error('Resolve the first operation before starting the same write.')
  }

  return { selection, selected }
}

export function saveChecks(ledger: Ledger, selected: Target[], append: boolean) {
  const state = ledger.data
  const selection = selected.map(key)
  const saved = append ? state.saved.filter((s) => !selection.includes(s.key)) : []
  saved.push(...selected.map((t) => ({ key: key(t), example: digest(t.check) })))
  if (saved.length > 12) throw Error('Up to twelve checks can be saved together.')
  state.saved = saved
}
