import { expect, test } from 'vitest'
import { activeMs, afterScan, needsConfirm, phaseLabel, pushLast } from './scan'

test('strip keeps the last 7 distinct paths, newest last', () => {
  let s: string[] = []
  for (const p of ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h']) s = pushLast(s, p)
  expect(s).toEqual(['b', 'c', 'd', 'e', 'f', 'g', 'h'])
  expect(pushLast(s, 'h')).toBe(s) // same newest: unchanged
  expect(pushLast(s, null)).toBe(s)
  expect(pushLast(s, '')).toBe(s)
  expect(pushLast(s, 'c')).toEqual(['b', 'd', 'e', 'f', 'g', 'h', 'c']) // a repeat moves to the end, no duplicates
})

test('paused time does not count', () => {
  expect(activeMs(1000, 11_000, 0, null)).toBe(10_000)
  expect(activeMs(1000, 11_000, 3000, null)).toBe(7000)
  expect(activeMs(1000, 11_000, 3000, 9000)).toBe(5000) // paused since 9000: 2000 more is excluded
})

test('cancel asks only after more than 10 s', () => {
  expect(needsConfirm(10_000)).toBe(false)
  expect(needsConfirm(10_001)).toBe(true)
})

test('phase label', () => {
  expect(phaseLabel('scan', false)).toBe('Finding images')
  expect(phaseLabel('encode', false)).toBe('Reading images')
  expect(phaseLabel('encode', true)).toBe('Comparing')
  expect(phaseLabel('compare', false)).toBe('Comparing')
})

test('a confirmed Stop beats a result that arrived meanwhile', () => {
  expect(afterScan(false, false)).toBe('review')
  expect(afterScan(true, false)).toBe('cancel')
  expect(afterScan(false, true)).toBe('stay')
  expect(afterScan(true, true)).toBe('stay')
})
