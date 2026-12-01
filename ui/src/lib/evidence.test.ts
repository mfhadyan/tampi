import { expect, test } from 'vitest'
import { composite, contrast, oneLine, parseColor, parseRGBA, percentile, scrollDone, scrollTarget, verdict } from './evidence'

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

test('parseRGBA reads every colour a browser may report, or throws', () => {
  const near = (c: string, want: number[], tol = 1) => parseRGBA(c).slice(0, 3).forEach((v, i) => expect(Math.abs(v - want[i])).toBeLessThanOrEqual(tol))
  near('oklab(0.5 0 0)', [99, 99, 99])
  near('oklch(0.5 0 0)', [99, 99, 99])
  near('oklch(0.628 0.2577 29.23)', [255, 0, 0], 3)
  near('lab(50 0 0)', [119, 119, 119])
  near('lab(100 0 0)', [255, 255, 255])
  near('color(display-p3 1 1 1)', [255, 255, 255])
  near('color(display-p3 1 0 0)', [255, 0, 0])
  near('color(srgb 0.5 0.25 1)', [128, 64, 255])
  expect(parseRGBA('rgb(0 0 0 / 50%)')[3]).toBeCloseTo(0.5)
  expect(parseRGBA('rgba(0, 0, 0, 0.25)')[3]).toBeCloseTo(0.25)
  expect(parseRGBA('oklab(0.5 0 0 / 0.4)')[3]).toBeCloseTo(0.4)
  expect(parseRGBA('#fff')).toEqual([255, 255, 255, 1])
  expect(parseColor('oklab(0.5 0 0 / 0)')).toBeNull()
  expect(() => parseRGBA('banana')).toThrow()
  expect(() => parseRGBA('color(rec2020 1 1 1)')).toThrow()
  expect(composite([0, 0, 0, 0.5], [255, 255, 255])).toEqual([128, 128, 128])
})

test('a check that measured nothing, or does not apply, does not pass', () => {
  expect(verdict(5, 0)).toEqual({ pass: true })
  expect(verdict(5, 1).pass).toBe(false)
  expect(verdict(0, 0)).toEqual({ pass: false, note: 'not measured: nothing matched' })
  expect(verdict(5, 0, false)).toEqual({ pass: false, note: 'does not apply to this screen' })
})

test('the scroll loop ends at a fractional maximum and when it stalls', () => {
  expect(scrollTarget(500)).toBe(1000)
  expect(scrollDone(4999.2, 5000, 100)).toBe(true) // clamped below an integer max at dpr 1.25
  expect(scrollDone(100, 5000, 100)).toBe(false)
  expect(scrollDone(0, 5000, 5501)).toBe(true) // never moves: time cap (max / 2,000 px/s + 3 s)
})
