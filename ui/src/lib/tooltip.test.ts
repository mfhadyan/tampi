import { expect, test } from 'vitest'
import { placeTip } from './tooltip'

test('placeTip', () => {
  expect(placeTip({ top: 300, bottom: 320, left: 490, width: 20 }, { width: 200, height: 60 }, 1000)).toEqual({
    top: 230, left: 400, below: false, ax: 100,
  })
  expect(placeTip({ top: 20, bottom: 40, left: 490, width: 20 }, { width: 200, height: 60 }, 1000).below).toBe(true)
  expect(placeTip({ top: 300, bottom: 320, left: 985, width: 20 }, { width: 200, height: 60 }, 1000).left).toBe(792)
})
