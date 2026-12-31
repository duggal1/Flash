import test from 'node:test'
import { cases, trial } from './trials.js'
import { measure } from './driver.js'
for (const id of cases)
  test(id + ' with an authored check selection', () => trial(id, 1, 'control', measure()))
