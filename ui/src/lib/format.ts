import type { Mode } from './api'

// Seconds per image on W1, Blast's 1,326 photos of about 1 MP (docs/benchmarks.md, Light mode).
const RATE: Record<Mode, number> = { fast: 0.04, light: 0.041, background: 0.087 }

export const count = (n: number) => n.toLocaleString('en-US')
export const pct = (cosine: number) => `${(cosine * 100).toFixed(1)}%`
export const images = (n: number) => `${count(n)} ${n === 1 ? 'image' : 'images'}`
/** Photos directly in the dataset folder are in the scan's `(root)` class. */
export const className = (name: string) => (name === '(root)' ? 'Not in a subfolder' : name)
export const files = (n: number) => `${count(n)} ${n === 1 ? 'file' : 'files'}`

const mins = (seconds: number) => Math.ceil(seconds / 60)

export function estimate(images: number, mode: Mode) {
  const s = images * RATE[mode]
  return s < 60 ? 'under 1 min' : `about ${mins(s)} min`
}

/** null until enough images are done for the rate to mean something. */
export function timeLeft(elapsedMs: number, done: number, total: number) {
  if (done < Math.max(8, total * 0.02)) return null
  const s = ((total - done) * (elapsedMs / done)) / 1000
  return s < 60 ? 'under 1 min left' : `${mins(s)} min left`
}

export const fileName = (rel: string) => rel.slice(rel.lastIndexOf('/') + 1)

export function shortPath(abs: string) {
  const sep = abs.includes('\\') ? '\\' : '/'
  const parts = abs.split(/[\\/]/)
  const lead = parts[0] === '' ? 1 : 0 // POSIX absolute: first real segment follows the empty one
  const segs = parts.slice(lead)
  if (segs.length <= 3) return abs
  return (lead ? sep : '') + [segs[0], '…', ...segs.slice(-2)].join(sep)
}
