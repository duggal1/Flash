import type { Entry } from './ledger.js'
import type { Target } from './contract.js'

export function sentence(t: Target, e: Entry): string {
  const prefix =
    t.check.title +
    ' on ' +
    (t.preview.port ? t.preview.build : t.preview.id + ' build ' + t.preview.build.slice(0, 7))
  switch (e.outcome) {
    case 'verified':
      return prefix + ' passed.'
    case 'failed':
      return (
        prefix +
        ' failed. ' +
        e.findings
          .filter((f) => !f.matched)
          .slice(0, 3)
          .map((f) => f.label + '. ' + f.detail)
          .join(' ')
      )
    case 'unknown':
      return prefix + ' is unverified. ' + e.note
    case 'running':
      return prefix + ' is still running.'
    case 'stopped':
      return prefix + ' stopped.'
    case 'superseded':
      return prefix + ' is out of date.'
  }
}

export function delivery(t: Target, e: Entry): string {
  const subject = t.check.title
  switch (e.delivery) {
    case 'delivered':
      return subject + ' finding delivered to its bound session.'
    case 'sending':
      return subject + ' delivery is pending.'
    case 'uncertain':
      return subject + ' delivery is unconfirmed. I kept the finding and won’t resend it.'
    case 'local':
      return subject + ' finding kept locally. No matching session was available.'
  }
}

export function details(t: Target, entry?: Entry) {
  return {
    key: t.preview.id + '/' + t.check.id,
    title: t.check.title,
    build: t.preview.build,
    goal: t.check.goal,
    profile: t.preview.profile,
    fixture: t.preview.fixture,
    outcome: entry?.outcome ?? 'unchecked',
    evidence: entry?.outcome === 'superseded' ? [] : (entry?.findings ?? []),
    observedBuild: entry?.build,
    methods: t.check.expect.map((o) => o.label),
    attempted: entry?.attempted ?? false,
    version: entry?.version,
    at: entry?.at,
    note: entry?.outcome === 'superseded' ? 'Previous check is out of date.' : entry?.note,
    delivery: entry?.delivery,
  }
}
