import { createHash } from 'node:crypto'
import { constants, closeSync, fstatSync, openSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { z } from 'zod'
import { staticPreview } from './static.js'

export const id = z.string().regex(/^[a-zA-Z0-9][a-zA-Z0-9._-]{0,79}$/)
const label = z
  .string()
  .trim()
  .min(1)
  .max(100)
  .refine((s) => !/[\p{C}]/u.test(s))
const selector = z.string().trim().min(1).max(300)
const path = z
  .string()
  .max(512)
  .refine((p) => {
    if (!p.startsWith('/') || p.startsWith('//') || /[\\#\s\p{C}]/u.test(p)) return false
    const url = new URL(p, 'http://127.0.0.1')
    return url.pathname + url.search === p
  })
const scalar = z.union([z.boolean(), z.number(), z.string().max(8192), z.null()])
const step = z.discriminatedUnion('op', [
  z.strictObject({ op: z.literal('open'), path }),
  z.strictObject({ op: z.literal('reopen'), path }),
  z.strictObject({ op: z.literal('wait'), selector }),
  z.strictObject({ op: z.literal('click'), selector, response: path.optional() }),
  z.strictObject({ op: z.literal('fill'), selector, value: z.string().max(8192) }),
  z.strictObject({ op: z.literal('check'), selector, checked: z.boolean(), capture: label.optional() }),
  z.strictObject({ op: z.literal('download'), selector }),
])
const observation = z.discriminatedUnion('kind', [
  z.strictObject({ kind: z.literal('checked'), label, selector, equals: z.boolean() }),
  z.strictObject({ kind: z.literal('value'), label, selector, equals: z.string().max(8192) }),
  z.strictObject({ kind: z.literal('text'), label, selector, equals: z.string().max(8192) }),
  z.strictObject({
    kind: z.literal('record'),
    label,
    path,
    field: z.array(label).min(1).max(8),
    equals: scalar,
  }),
  z.strictObject({ kind: z.literal('csv'), label, column: label, ids: z.array(id).min(1).max(1000) }),
])
const check = z
  .strictObject({
    id,
    title: label,
    goal: z
      .string()
      .trim()
      .min(1)
      .max(300)
      .refine((s) => !/[\p{C}]/u.test(s)),
    steps: z.array(step).min(1).max(64),
    writes: z.array(path).max(16).default([]),
    expect: z.array(observation).min(1).max(20),
  })
  .superRefine((c, ctx) => {
    const fail = (message: string) => ctx.addIssue({ code: 'custom', message })
    if (c.steps[0]?.op !== 'open') fail('Start with an open step.')
    const posts = c.steps.flatMap((s) => (s.op === 'click' && s.response ? [s.response] : []))
    if (
      new Set(c.writes).size !== c.writes.length ||
      posts.length !== c.writes.length ||
      new Set(posts).size !== posts.length ||
      posts.some((p) => !c.writes.includes(p))
    )
      fail('Each authorized write needs one click and an observed response.')
    const downloads = c.steps.filter((s) => s.op === 'download').length
    if (downloads !== Number(c.expect.some((a) => a.kind === 'csv')))
      fail('Each CSV check needs one download.')
    if (downloads) {
      const before = c.steps.slice(
        0,
        c.steps.findIndex((s) => s.op === 'download'),
      )
      const captures = c.steps.filter((s) => s.op === 'check' && s.capture)
      if (
        !captures.length ||
        captures.some((s) => !before.includes(s) || s.op !== 'check' || !s.checked)
      )
        fail('Capture selected IDs before export.')
    }
    if (posts.length && !c.expect.some((o) => o.kind === 'record'))
      fail('A write needs an independent saved record.')
    if (new Set(c.expect.map((a) => a.label)).size !== c.expect.length)
      fail('Use unique evidence labels.')
  })
export const identity = z.strictObject({ project: id, build: id, profile: id, fixture: id })
const preview = identity
  .omit({ project: true })
  .extend({ id, port: z.number().int().min(1024).max(65535) })
const manifest = z
  .strictObject({
    version: z.literal(1),
    project: id,
    previews: z.array(preview).min(1).max(6),
    checks: z.array(check).min(1).max(60),
  })
  .refine(
    (c) =>
      new Set(c.checks.map((t) => t.id)).size === c.checks.length &&
      new Set(c.previews.map((p) => p.id)).size === c.previews.length &&
      new Set(c.previews.map((p) => p.port)).size === c.previews.length,
    'Duplicate check, preview or port.',
  )

const siteManifest = z
  .strictObject({
    version: z.literal(1),
    project: id,
    checks: z.array(check).min(1).max(60),
    sites: z
      .array(
        z.strictObject({
          id,
          profile: id,
          fixture: id,
          directory: z.string().min(1).max(512),
          files: z.array(z.string().min(1).max(512)).min(1).max(256),
        }),
      )
      .min(1)
      .max(6),
  })
  .refine(
    (c) =>
      new Set(c.sites.map((s) => s.id)).size === c.sites.length &&
      new Set(c.checks.map((c) => c.id)).size === c.checks.length &&
      c.checks.every((c) => !c.writes.length && c.expect.every((e) => e.kind !== 'record')),
    'Use unique static sites and read-only checks.',
  )

export type Contract = z.infer<typeof manifest>
export type Check = z.infer<typeof check>
export type Preview = z.infer<typeof preview>
export type Observation = z.infer<typeof observation>
export type Step = z.infer<typeof step>
export type Identity = z.infer<typeof identity>

export function digest(value: unknown): string {
  const json = JSON.stringify(value, (_key: string, v: unknown): unknown => {
    if (!v || typeof v !== 'object' || Array.isArray(v)) return v
    return Object.fromEntries(
      Object.keys(v)
        .sort()
        .map((k) => [k, Reflect.get(v, k)]),
    )
  })
  return createHash('sha256').update(json).digest('hex')
}

export function readSmallFile(file: string, max: number): string {
  const fd = openSync(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const stats = fstatSync(fd)
    if (!stats.isFile() || stats.size > max) throw Error('Expected a small regular file.')
    return readFileSync(fd, 'utf8')
  } finally {
    closeSync(fd)
  }
}

export function load(folder: string): Contract {
  let input: unknown
  try {
    input = JSON.parse(readSmallFile(join(folder, 'flash.review.json'), 256 * 1024))
  } catch {
    throw Error('Choose a project with a valid flash.review.json file.')
  }
  if (input && typeof input === 'object' && 'sites' in input) {
    const result = siteManifest.safeParse(input)
    if (!result.success)
      throw Error('Invalid static review. Use read-only checks and explicitly list each file.')
    const { sites, ...data } = result.data
    const budget = { remaining: 16 * 1024 * 1024 }
    try {
      return { ...data, previews: sites.map((s, i) => staticPreview(folder, s, i, budget)) }
    } catch {
      throw Error('Static site unavailable. Check its files, paths, links and size.')
    }
  }
  const result = manifest.safeParse(input)
  if (!result.success) {
    const at = result.error.issues[0]?.path.join('.')
    throw Error('Invalid review configuration' + (at ? ' at ' + at : '') + '.')
  }
  return result.data
}

export type Target = { project: string; preview: Preview; check: Check }

export function targets(c: Contract): Target[] {
  return c.previews.flatMap((preview) =>
    c.checks.map((check) => ({ project: c.project, preview, check })),
  )
}

export function key(t: Target): string {
  return t.preview.id + '/' + t.check.id
}

export function revision(t: Target): string {
  return digest([identityOf(t), key(t), t.check])
}

export function identityOf(t: Target): Identity {
  const { build, fixture, profile } = t.preview
  return { project: t.project, build, fixture, profile }
}

export class Missing extends Error {}
