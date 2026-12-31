import { parse } from 'csv-parse/sync'
import { z } from 'zod'
import { id, Missing, type Observation } from './contract.js'
import { record, type Run } from './preview.js'

const count = z.number().int().min(0).max(5000)
export const totals = z.strictObject({
  selected: count,
  downloaded: count,
  missing: count,
  extra: count,
})
export const finding = z.strictObject({
  label: z.string().min(1).max(100),
  matched: z.boolean(),
  detail: z.string().max(350),
  counts: totals.optional(),
  rows: z
    .array(z.strictObject({ id, selected: count, downloaded: count }))
    .max(12)
    .optional(),
})
export type Finding = z.infer<typeof finding>

function frequencies(items: string[]): Map<string, number> {
  const counts = new Map<string, number>()
  for (const item of items) counts.set(item, (counts.get(item) ?? 0) + 1)
  return counts
}

function difference(left: string[], right: string[]): string[] {
  const counts = frequencies(right)
  return left.filter((item) => {
    const n = counts.get(item) ?? 0
    if (!n) return true
    counts.set(item, n - 1)
    return false
  })
}

function list(ids: string[]): string {
  return (
    ids
      .slice(0, 3)
      .map((v) => v.slice(0, 32))
      .join(', ') + (ids.length > 3 ? ' and ' + (ids.length - 3) + ' more' : '')
  )
}

export function exportEvidence(
  o: Extract<Observation, { kind: 'csv' }>,
  selected: string[],
  file?: Buffer,
): Finding {
  if (!file || difference(o.ids, selected).length || difference(selected, o.ids).length)
    throw new Missing('Could not verify the selection and file together.')
  const matrix: unknown = parse(file, {
    bom: true,
    record_delimiter: ['\r\n', '\n', '\r'],
    skip_empty_lines: true,
    max_record_size: 65536,
  })
  const rows = z.array(z.array(z.string())).min(1).max(5001).parse(matrix)
  const header = rows.shift()
  if (!header || header.filter((field) => field === o.column).length !== 1)
    throw new Missing('The exported column is absent or ambiguous.')
  const col = header.indexOf(o.column)
  const actual = rows.map((row) => id.parse(row[col]))
  const missing = difference(selected, actual)
  const extra = difference(actual, selected)
  const matched = !missing.length && !extra.length
  const requested = frequencies(selected)
  const exported = frequencies(actual)
  const facts = Array.from(requested, ([id, selected]) => ({
    id,
    selected,
    downloaded: exported.get(id) ?? 0,
  }))
  facts.sort((a, b) => Number(b.selected !== b.downloaded) - Number(a.selected !== a.downloaded))
  const repeated = extra.filter((v) => requested.has(v))
  const unexpected = extra.length - repeated.length
  const detail = matched
    ? 'All ' + selected.length + ' selected rows matched.'
    : [
        missing.length && 'Missing ' + list(missing) + '.',
        repeated.length && 'Extra ' + list(repeated) + '.',
        unexpected && unexpected + ' unselected ' + (unexpected === 1 ? 'row.' : 'rows.'),
      ]
        .filter(Boolean)
        .join(' ')
  return {
    label: o.label,
    matched,
    detail,
    rows: facts.slice(0, 12),
    counts: {
      selected: selected.length,
      downloaded: actual.length,
      missing: missing.length,
      extra: extra.length,
    },
  }
}

export function compare(o: Exclude<Observation, { kind: 'csv' }>, actual: unknown): Finding {
  if (actual === undefined || (typeof actual === 'object' && actual !== null))
    throw new Missing('The expected field could not be read.')
  const matched = actual === o.equals
  const detail =
    typeof actual === 'boolean' && typeof o.equals === 'boolean'
      ? (actual ? 'On' : 'Off') + (matched ? '.' : ' instead of ' + (o.equals ? 'on.' : 'off.'))
      : matched
        ? 'Matched.'
        : 'Different from expected.'
  return { label: o.label, matched, detail }
}

export async function readRecord(
  run: Run,
  o: Extract<Observation, { kind: 'record' }>,
  reads: Map<string, Promise<unknown>>,
): Promise<Finding> {
  const response = reads.get(o.path) ?? record(run, o.path)
  reads.set(o.path, response)
  let value: unknown = await response
  for (const part of o.field) {
    if (!value || typeof value !== 'object' || !Object.hasOwn(value, part))
      throw new Missing('The saved field was unavailable.')
    value = Reflect.get(value, part)
  }
  return compare(o, value)
}
