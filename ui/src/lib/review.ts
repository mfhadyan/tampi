import type { Row } from './api'

export type View = { kind: 'lookalikes' } | { kind: 'all' } | { kind: 'class'; name: string }

const isPair = (r: Row) => r.action === 'move' || r.kept_back

export function pairs(rows: Row[]): Row[] {
  return rows.filter(isPair).sort((a, b) => a.cosine - b.cosine || (a.rel_path < b.rel_path ? -1 : a.rel_path > b.rel_path ? 1 : 0))
}

export function list(rows: Row[], view: View, tHash: number): Row[] {
  const p = pairs(rows)
  if (view.kind === 'lookalikes') return p.filter((r) => r.hamming > tHash)
  if (view.kind === 'class') return p.filter((r) => r.class === view.name)
  return p
}

export function counts(rows: Row[], tHash: number) {
  const p = pairs(rows)
  const byClass = new Map<string, number>()
  for (const r of p) byClass.set(r.class, (byClass.get(r.class) ?? 0) + 1)
  return {
    lookalikes: p.filter((r) => r.hamming > tHash).length,
    all: p.length,
    classes: [...byClass].sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)) as [string, number][],
    moves: rows.filter((r) => r.action === 'move').length,
    keptBack: rows.filter((r) => r.kept_back).length,
    stays: rows.filter((r) => r.action === 'check' && !r.kept_back).length,
  }
}

/** The pairs with matching pixels that will move: what the Look-alikes list leaves to the Move button. */
export const restRows = (rows: Row[], tHash: number): Row[] => pairs(rows).filter((r) => r.action === 'move' && r.hamming <= tHash)
export const rest = (rows: Row[], tHash: number): number => restRows(rows, tHash).length

export const replaceGroup = (rows: Row[], groupId: number, next: Row[]): Row[] => [
  ...rows.filter((r) => r.group_id !== groupId),
  ...next,
]

export const replaceRow = (rows: Row[], next: Row): Row[] =>
  rows.map((r) => (r.group_id === next.group_id && r.rel_path === next.rel_path ? next : r))

const movesIn = (rows: Row[], g: number) => rows.filter((r) => r.group_id === g && r.action === 'move').length

export function swapNote(before: Row[], after: Row[], groupId: number): string | null {
  const d = movesIn(after, groupId) - movesIn(before, groupId)
  if (d > 0) return `${d} more in this group now move${d === 1 ? 's' : ''}`
  if (d < 0) return `${-d} in this group now ${d === -1 ? 'stays' : 'stay'}`
  return null
}

export function changeCount(original: Row[], current: Row[]): number {
  const keeper = new Map<number, string>()
  for (const r of original) keeper.set(r.group_id, r.keeper)
  const changed = new Set<number>()
  for (const r of current) if (keeper.has(r.group_id) && keeper.get(r.group_id) !== r.keeper) changed.add(r.group_id)
  return current.filter((r) => r.kept_back).length + changed.size
}

export const pairKey = (r: Row): string => `${r.group_id}:${[r.keeper, r.rel_path].sort().join('|')}`

export function step(rows: Row[], key: string | null, delta: 1 | -1): string | null {
  if (!rows.length) return null
  const i = key === null ? -1 : rows.findIndex((r) => pairKey(r) === key)
  if (i < 0) return pairKey(rows[0])
  return pairKey(rows[Math.min(rows.length - 1, Math.max(0, i + delta))])
}

/** The ring leaving a pair marks it reviewed only when it moves down the list (or the list empties): going up never marks. */
export function leave(seen: Set<string>, rows: Row[], from: string | null, to: string | null): Set<string> {
  if (from === null || seen.has(from)) return seen
  const i = rows.findIndex((r) => pairKey(r) === from)
  if (i < 0) return seen
  const j = to === null ? rows.length : rows.findIndex((r) => pairKey(r) === to)
  return j > i ? new Set(seen).add(from) : seen
}

export const PAGE_SIZES = [20, 50, 100] as const
export const PAGE_SIZE = 50

/** Pages are numbered from 1; an empty list still has one page. */
export const pageCount = (total: number, size: number): number => Math.max(1, Math.ceil(total / size))

/** The rows of a page; a page past the end shows the last one. */
export function pageRows(rows: Row[], page: number, size: number): Row[] {
  const p = Math.min(Math.max(1, page), pageCount(rows.length, size))
  return rows.slice((p - 1) * size, p * size)
}

/** The page holding `key`, or the first page when it is not in the list. */
export function pageOf(rows: Row[], key: string | null, size: number): number {
  const i = key === null ? -1 : rows.findIndex((r) => pairKey(r) === key)
  return i < 0 ? 1 : Math.floor(i / size) + 1
}

/** The first pair of a page, where the ring goes when the page changes. */
export const pageFirst = (rows: Row[], page: number, size: number): string | null => {
  const r = pageRows(rows, page, size)[0]
  return r ? pairKey(r) : null
}

export const defaultView = (rows: Row[], tHash: number): View =>
  counts(rows, tHash).lookalikes > 0 ? { kind: 'lookalikes' } : { kind: 'all' }
