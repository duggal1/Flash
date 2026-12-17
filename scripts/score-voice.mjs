import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const read = (name) =>
  readFileSync(new URL('../docs/history/results/m1/' + name + '.jsonl', import.meta.url), 'utf8')
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
const quantiles = (values) => {
  assert(values.length && values.every((n) => Number.isFinite(n) && n >= 0))
  const sorted = [...values].sort((a, b) => a - b)
  const mean = values.reduce((a, b) => a + b, 0) / values.length
  return {
    n: sorted.length,
    mean: Number(mean.toFixed(3)),
    populationSD: Number(
      Math.sqrt(values.reduce((a, b) => a + (b - mean) ** 2, 0) / values.length).toFixed(3),
    ),
    ...Object.fromEntries(
      [50, 95, 99].map((p) => [
        'p' + p,
        Number(sorted[Math.ceil((p * sorted.length) / 100) - 1].toFixed(3)),
      ]),
    ),
  }
}
const words = (s) => s.toLowerCase().match(/[a-z0-9']+/g) ?? []
function edits(a, b) {
  let row = Array.from({ length: b.length + 1 }, (_, i) => i)
  for (const token of a) {
    const next = [row[0] + 1]
    b.forEach((word, i) =>
      next.push(Math.min(row[i] + Number(word !== token), next[i] + 1, row[i + 1] + 1)),
    )
    row = next
  }
  return row[b.length]
}
const cases = (rows) => rows.filter((r) => r.stage === 'asr')
const references = cases(read('flash-oldlive')).map(({ id, expected }) => [id, expected])
assert.equal(new Set(references.map(([id]) => id)).size, 8)
function accuracy(rows) {
  assert.deepEqual(
    rows.map(({ id, expected }) => [id, expected]),
    references,
  )
  const distances = rows.map((r) => edits(words(r.expected), words(r.text)))
  const count = rows.reduce((n, r) => n + words(r.expected).length, 0)
  const errors = distances.reduce((a, b) => a + b, 0)
  return {
    exact: distances.filter((n) => n === 0).length,
    commands: rows.length,
    errors,
    words: count,
    wer: Number((errors / count).toFixed(4)),
  }
}
const profiles = process.argv.includes('--acceptance')
  ? [
      'flash-original',
      'candidate',
      '../acceptance/nemo-',
      '../acceptance/worker-',
      '../acceptance/final-',
      '../acceptance/quiet-',
    ]
  : ['flash-original', 'candidate']
for (const name of profiles) {
  const runs = [1, 2, 3].map((i) => read(name + i))
  const all = runs.flat()
  const stages = (stage) => all.filter((r) => r.stage === stage)
  const tts = stages('tts')
  assert.equal(tts.length, 9)
  const report = {}
  for (const stage of ['listen', 'speak']) {
    const records = stages(stage)
    assert.equal(records.length, 3)
    report[stage] = quantiles(records.map((r) => r.ready_ms))
    report[stage + 'Verification'] = quantiles(records.map((r) => r.verify_ms))
  }
  report.both = quantiles(
    runs.map((run) => Math.max(...run.filter((r) => r.ready_ms).map((r) => r.ready_ms))),
  )
  report.firstSynthesis = quantiles(tts.filter((r) => !r.run).map((r) => r.first_ms))
  report.residentSynthesis = quantiles(tts.filter((r) => r.run).map((r) => r.first_ms))
  report.totalDecode = quantiles(cases(all).map((r) => r.decode_ms))
  report.realtimeFactor = runs.map((run) => {
    const asr = cases(run)
    return Number(
      (asr.reduce((s, r) => s + r.audio_ms, 0) / asr.reduce((s, r) => s + r.decode_ms, 0)).toFixed(3),
    )
  })
  report.decoderFlush = quantiles(cases(all).map((r) => r.final_ms))
  report.missingPartials = cases(all).filter((r) => r.partial_input_ms === null).length
  report.firstPartialAudioConsumed = quantiles(
    cases(all)
      .map((r) => r.partial_input_ms)
      .filter(Number.isFinite),
  )
  report.accuracy = runs.map((run) => accuracy(cases(run)))
  console.log(name, JSON.stringify(report))
}
if (process.argv.includes('--acceptance')) {
  console.log('runtimeReplay', JSON.stringify(accuracy(cases(read('../acceptance/replay')))))
  for (const { case: name, samples } of read('../acceptance/micro'))
    console.log(name, 'ns', quantiles(samples))
}
for (const file of ['flash-oldlive', 'flash-replay', 'flash-replay480'])
  console.log(file, accuracy(cases(read(file))))
for (const { case: name, samples } of read('micro')) console.log(name, 'ns', quantiles(samples))
