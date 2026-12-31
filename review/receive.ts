import { realpathSync, writeSync } from 'node:fs'
import { key, load, targets } from './contract.js'
import { receive } from './channel.js'

const folder = realpathSync(process.cwd())
const t = targets(load(folder)).find((item) => key(item) === process.argv[2])
const session = process.env.CODEX_THREAD_ID ?? process.env.CLAUDE_CODE_SESSION_ID
if (!session || !t) {
  console.error('Run from the selected project, in an existing session, with a preview/check ID.')
  process.exit(1)
}
const turn = process.argv[3] ?? process.env.CODEX_TURN_ID
if (!turn) {
  console.error('Supply an identifier for this turn.')
  process.exit(1)
}
await receive(
  folder,
  t,
  session,
  turn,
  (packet) => {
    writeSync(
      1,
      JSON.stringify({
        source: 'Flash',
        check: key(t),
        build: t.preview.build,
        failedExpectations: packet.gaps.map((index) => ({
          index,
          method: t.check.expect[index - 1]?.kind,
        })),
        counts: packet.counts,
        operation: packet.id,
        version: packet.version,
      }) + '\n',
    )
  },
  () => console.error('Waiting for a finding about ' + key(t) + ' on ' + t.preview.build + '.'),
)
