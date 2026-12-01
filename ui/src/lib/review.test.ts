import { describe, expect, it } from 'vitest'
import type { Row } from './api'
import { changeCount, counts, defaultView, list, pairKey, replaceGroup, replaceRow, rest, restRows, step, swapNote } from './review'

const row = (o: Partial<Row>): Row => ({
  group_id: 0, class: 'a', action: 'move', rel_path: 'x.jpg', keeper: 'k.jpg', cosine: 0.99, hamming: 0,
  file_size: 1, kept_back: false, src: '/x', keeper_src: '/k', ...o,
})

const rows: Row[] = [
  row({ group_id: 0, class: 'a', rel_path: 'a1', cosine: 0.86, hamming: 3 }),
  row({ group_id: 0, class: 'a', rel_path: 'a2', cosine: 0.93, hamming: 2 }),
  row({ group_id: 1, class: 'a', rel_path: 'b1', cosine: 0.9714, hamming: 22 }),
  row({ group_id: 1, class: 'b', rel_path: 'b2', cosine: 0.975, hamming: 12 }),
  row({ group_id: 2, class: 'b', rel_path: 'c1', cosine: 0.99, hamming: 1 }),
  row({ group_id: 2, class: 'b', rel_path: 'c2', cosine: 0.999, hamming: 0 }),
  row({ group_id: 1, class: 'a', rel_path: 'b3', cosine: 0.972, hamming: 30, action: 'check', kept_back: true }),
  row({ group_id: 2, class: 'b', rel_path: 'c3', cosine: 0.8, hamming: 40, action: 'check' }),
]

describe('review', () => {
  it('lists, counts, rest', () => {
    expect(list(rows, { kind: 'lookalikes' }, 4).map((r) => r.cosine)).toEqual([0.9714, 0.972, 0.975])
    expect(list(rows, { kind: 'class', name: 'b' }, 4).map((r) => r.rel_path)).toEqual(['b2', 'c1', 'c2'])
    expect(counts(rows, 4)).toMatchObject({
      lookalikes: 3, all: 7, moves: 6, keptBack: 1, stays: 1, classes: [['a', 4], ['b', 3]],
    })
    expect(rest(rows, 4)).toBe(4)
    // a kept-back pair with matching pixels does not move, so the rest line does not count it
    const keptMatch = row({ group_id: 3, rel_path: 'd1', hamming: 2, action: 'check', kept_back: true })
    expect(rest([...rows, keptMatch], 4)).toBe(4)
    expect(restRows([...rows, keptMatch], 4).map((r) => r.rel_path)).toEqual(['a1', 'a2', 'c1', 'c2'])
  })

  const before = [row({ group_id: 0, rel_path: 'p' }), row({ group_id: 0, action: 'check', rel_path: 'q' })]
  const after = [1, 2, 3].map((i) => row({ group_id: 0, rel_path: `r${i}`, keeper: 'q' }))
  it('swapNote and replace', () => {
    const merged = replaceGroup([...before, row({ group_id: 5 })], 0, after)
    expect(merged.length).toBe(4)
    expect(swapNote(before, merged, 0)).toBe('2 more in this group now move')
    expect(swapNote(merged, before, 0)).toBe('2 in this group now stay')
    expect(swapNote(before, [before[0], row({ group_id: 0, action: 'check', rel_path: 'z' })], 0)).toBeNull()
    expect(swapNote([...before, row({ rel_path: 'm' })], before, 0)).toBe('1 in this group now stays')
    expect(replaceRow(before, { ...before[0], kept_back: true })[0].kept_back).toBe(true)
  })

  it('changeCount', () => {
    const orig = rows.map((r) => ({ ...r, kept_back: false }))
    const kb = replaceRow(orig, { ...orig[0], kept_back: true })
    const swapped = kb.map((r) => (r.group_id === 2 ? { ...r, keeper: 'other' } : r))
    expect(changeCount(orig, orig)).toBe(0)
    expect(changeCount(orig, swapped)).toBe(2)
    const back = swapped.map((r) => (r.group_id === 2 ? { ...r, keeper: 'k.jpg' } : r))
    expect(changeCount(orig, back.map((r, i) => ({ ...r, kept_back: orig[i].kept_back })))).toBe(0)
  })

  it('pairKey survives a swap', () => {
    const originalRow = row({ rel_path: 'a', keeper: 'b' })
    const swappedRow = row({ rel_path: 'b', keeper: 'a' })
    expect(pairKey(swappedRow)).toBe(pairKey(originalRow))
  })

  it('step and defaultView', () => {
    const look = list(rows, { kind: 'lookalikes' }, 4)
    const first = pairKey(look[0])
    expect(step(look, first, -1)).toBe(first)
    expect(step(look, null, 1)).toBe(first)
    expect(step(look, first, 1)).toBe(pairKey(look[1]))
    expect(step(look, pairKey(look[2]), 1)).toBe(pairKey(look[2]))
    expect(step([], null, 1)).toBeNull()
    const onlyFingerprintMatchRows = rows.filter((r) => r.hamming <= 4)
    expect(defaultView(onlyFingerprintMatchRows, 4)).toEqual({ kind: 'all' })
    expect(defaultView(rows, 4)).toEqual({ kind: 'lookalikes' })
  })
})
