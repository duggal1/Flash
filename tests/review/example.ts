import { copyFileSync, cpSync, mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fixture } from './fixture.js'

function choose(folder: string) {
  console.log('Choose this code folder in Flash Settings, then select Review.')
  console.log(folder)
}

if (process.argv[2] === '--pricing') {
  const folder = mkdtempSync(join(tmpdir(), 'flash-pricing-'))
  cpSync('tests/cases/project', folder, { recursive: true })
  copyFileSync('tests/review/examples/price.json', join(folder, 'flash.review.json'))
  choose(folder)
  console.log('Ask Flash whether a group of six receives the admission discount.')
} else {
  const f = await fixture(0, [
    { id: 'candidate', mode: 'duplicate' },
    { id: 'control', mode: 'good' },
    { id: 'unavailable', mode: 'no-file' },
  ])
  choose(f.folder)
  console.log('Ask Flash to compare the selected invoice export across all three builds.')
  console.log('The local previews stay available until you press Control-C.')
  for (const signal of ['SIGTERM', 'SIGINT'])
    process.once(signal, () => {
      f.stop()
      process.exit()
    })
}
