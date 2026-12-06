import type { Phase } from './api'

const STRIP = 7

/** The last 7 distinct paths, newest last. Returns `strip` itself when nothing changes. */
export function pushLast(strip: string[], last: string | null): string[] {
  if (!last || strip[strip.length - 1] === last) return strip
  return [...strip.filter((p) => p !== last), last].slice(-STRIP)
}

/** Scan time with the paused stretches taken out; `pausedAt` is when the current pause began, if paused. */
export const activeMs = (startedAt: number, now: number, pausedMs: number, pausedAt: number | null) =>
  now - startedAt - pausedMs - (pausedAt === null ? 0 : now - pausedAt)

/** Cancel asks only once there is work worth losing. */
export const needsConfirm = (activeElapsedMs: number) => activeElapsedMs > 10_000

export const phaseLabel = (phase: Phase, comparing: boolean) =>
  comparing || phase === 'compare' || phase === 'group' ? 'Comparing' : phase === 'scan' ? 'Finding images' : 'Reading images'

/** Where a finished scan or review goes: Stop wins over a result that arrived while its dialog was open. */
export const afterScan = (cancelled: boolean, gone: boolean) => (gone ? 'stay' : cancelled ? 'cancel' : 'review')
