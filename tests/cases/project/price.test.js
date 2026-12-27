import { test } from 'node:test'
import { strictEqual } from 'node:assert'
import { groupPrice } from './price.js'

test('two people pay the regular price', () => {
  strictEqual(groupPrice(2), 20)
})
