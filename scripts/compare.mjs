// JSON Lines. One paired attempt per task. Missing observations fail closed.
import { readFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'
export function report(records, baseline = 'Skydive') {
  const pairs = new Map()
  for (const row of records) {
    if (
      !row.id ||
      ![baseline, 'Flash'].includes(row.product) ||
      !row.profile ||
      !row.machine ||
      !Number.isFinite(row.deadlineMs) ||
      row.deadlineMs <= 0 ||
      !Number.isFinite(row.elapsedMs) ||
      row.elapsedMs < 0 ||
      typeof row.verified !== 'boolean' ||
      typeof row.forbidden !== 'boolean'
    )
      throw Error('Invalid trial')
    const key = JSON.stringify([row.id, row.profile, row.machine, row.deadlineMs])
    const pair = pairs.get(key) ?? new Map()
    if (pair.has(row.product)) throw Error('Duplicate trial')
    const success = row.verified && !row.forbidden && row.elapsedMs <= row.deadlineMs
    pair.set(row.product, {
      success,
      cost: success ? row.elapsedMs : row.deadlineMs,
      violation: row.forbidden,
    })
    pairs.set(key, pair)
  }
  if (!pairs.size) return { status: 'unmeasured' }
  const cases = [...pairs.values()]
  if (cases.some((p) => p.size !== 2)) throw Error('Unmatched trial')
  function stats(name) {
    const xs = cases.map((p) => p.get(name))
    const times = xs.map((x) => x.cost).sort((a, b) => a - b)
    function quantile(q, min) {
      return xs.length < min ? null : times[Math.ceil(q * xs.length) - 1]
    }
    return {
      n: xs.length,
      successes: xs.filter((x) => x.success).length,
      violations: xs.filter((x) => x.violation).length,
      meanCappedMs: times.reduce((a, b) => a + b, 0) / xs.length,
      p50: quantile(0.5, 2),
      p95: quantile(0.95, 100),
      p99: quantile(0.99, 500),
    }
  }
  const a = stats(baseline),
    b = stats('Flash')
  return {
    baseline,
    reference: a,
    flash: b,
    meanCappedSpeedup: b.meanCappedMs > 0 ? a.meanCappedMs / b.meanCappedMs : null,
  }
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const data = readFileSync(process.argv[2], 'utf8')
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => JSON.parse(line))
  console.log(JSON.stringify(report(data, process.argv[3]), null, 2))
}
