import { expect, test } from 'vitest'
import { contrast, oneLine, parseColor, percentile } from './evidence'

test('evidence helpers', () => {
  expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 1)
  expect(contrast('#767676', '#ffffff')).toBeGreaterThanOrEqual(4.5)
  expect(contrast('#777777', '#ffffff')).toBeLessThan(4.5)
  expect(contrast('#dedad2', '#ffffff')).toBeLessThan(3)
  expect(parseColor('rgb(31, 95, 191)')).toEqual([31, 95, 191])
  expect(parseColor('rgba(0, 0, 0, 0)')).toBeNull()
  expect(percentile([10, 20, 30, 40, 50, 60, 70, 80, 90, 100], 0.95)).toBe(100)
  expect(oneLine([{ top: 10 }, { top: 10.4 }])).toBe(true)
  expect(oneLine([{ top: 10 }, { top: 28 }])).toBe(false)
})
