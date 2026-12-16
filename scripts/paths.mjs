import { readFileSync, writeFileSync } from 'node:fs'
const paths = JSON.parse(readFileSync('public/cursors.json', 'utf8'))
let output =
  'import CoreGraphics\nfunc cursorPath(_ key:String)->CGPath {\n let p = CGMutablePath()\n switch key {\n'
for (const [name, d] of Object.entries(paths)) {
  output += 'case "' + name + '":\n'
  let x = 0,
    y = 0
  for (const [, op, chunk] of d.matchAll(/([MLHVQCZ])([^MLHVQCZ]*)/g)) {
    const n = chunk.trim().split(/\s+/).map(Number)
    const point = (a, b) => 'CGPoint(x:' + a + ',y:' + b + ')'
    if (op === 'Z') {
      output += ' p.closeSubpath()\n'
      continue
    }
    if (op !== 'V') x = op === 'H' ? n[0] : n.at(-2)
    if (op !== 'H') y = n.at(-1)
    const args =
      op === 'Q'
        ? ',control:' + point(n[0], n[1])
        : op === 'C'
          ? ',control1:' + point(n[0], n[1]) + ',control2:' + point(n[2], n[3])
          : ''
    output +=
      ' p.' +
      ({ M: 'move', C: 'addCurve', Q: 'addQuadCurve' }[op] ?? 'addLine') +
      '(to:' +
      point(x, y) +
      args +
      ')\n'
  }
}
writeFileSync('native/Shapes.swift', output + 'default: break\n }\n return p\n}\n')
const logo = readFileSync('public/logo.svg', 'utf8').trim()
writeFileSync('native/Shapes.swift', '\nlet flashSVG = ##"' + logo + '"##\n', { flag: 'a' })
