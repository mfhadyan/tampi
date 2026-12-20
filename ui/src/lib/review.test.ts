import { describe, expect, it } from 'vitest'
import type { Row } from './api'
import { changeCount, counts, defaultView, leave, list, PAGE_SIZE, PAGE_SIZES, pageCount, pageFirst, pageOf, pageRows, pairKey, replaceGroup, replaceRow, rest, restRows, step, swapNote } from './review'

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

  it('leave marks the pair the ring left going down', () => {
    const r = [row({ group_id: 1, rel_path: 'a' }), row({ group_id: 2, rel_path: 'b' }), row({ group_id: 3, rel_path: 'c' })]
    const k = r.map(pairKey)
    const none = new Set<string>()
    const one = leave(none, r, k[0], k[1])
    expect([...one]).toEqual([k[0]]) // ↓ marks the pair left
    expect(none.size).toBe(0) // a new set, so Svelte sees it
    expect(leave(none, r, k[1], k[0])).toBe(none) // ↑ marks nothing
    expect(leave(none, r, k[0], k[2])).toEqual(new Set([k[0]])) // a click further down marks only the pair left
    expect(leave(none, r, k[2], k[0])).toBe(none) // a click further up marks nothing
    expect(leave(one, r, k[0], k[1])).toBe(one) // already marked: the same set
    expect(leave(one, r, k[1], k[0])).toBe(one) // going back up never unmarks
    expect(leave(none, r, k[0], k[0])).toBe(none) // clicking the ringed pair again
    expect(leave(none, r, null, k[0])).toBe(none) // no ring yet
    expect(leave(none, r, k[2], null)).toEqual(new Set([k[2]])) // K/S/Space, or a list emptied by them
    expect(leave(none, r, 'gone', k[1])).toBe(none) // a pair not in the list
  })

  describe('pages', () => {
    const big = Array.from({ length: 120 }, (_, i) => row({ group_id: i, rel_path: `p${i}`, cosine: 0.8 + i / 1000 }))
    const key = (i: number) => pairKey(big[i])

    it('counts pages, and an empty list has one', () => {
      expect([0, 1, 50, 51, 100, 101, 120].map((n) => pageCount(n, 50))).toEqual([1, 1, 1, 2, 2, 3, 3])
      expect(pageCount(120, 20)).toBe(6)
      expect(pageCount(120, 100)).toBe(2)
      expect(PAGE_SIZES).toContain(PAGE_SIZE)
    })

    it('slices a page, clamped to the existing ones', () => {
      expect(pageRows(big, 1, 50).map((r) => r.rel_path)).toEqual(big.slice(0, 50).map((r) => r.rel_path))
      expect(pageRows(big, 3, 50).length).toBe(20) // the last page holds the rest
      expect(pageRows(big, 9, 50)).toEqual(pageRows(big, 3, 50))
      expect(pageRows(big, 0, 50)).toEqual(pageRows(big, 1, 50))
      expect(pageRows([], 1, 50)).toEqual([])
    })

    it('finds the page holding a pair, and the first pair of a page', () => {
      expect([0, 49, 50, 99, 100, 119].map((i) => pageOf(big, key(i), 50))).toEqual([1, 1, 2, 2, 3, 3])
      expect(pageOf(big, key(60), 20)).toBe(4)
      expect(pageOf(big, 'gone', 50)).toBe(1)
      expect(pageOf(big, null, 50)).toBe(1)
      expect(pageFirst(big, 2, 50)).toBe(key(50))
      expect(pageFirst(big, 9, 50)).toBe(key(100)) // clamped to the last page
      expect(pageFirst([], 1, 50)).toBeNull()
    })

    it('stepping across a boundary lands on the next page, and back', () => {
      const down = step(big, key(49), 1)
      expect(down).toBe(key(50))
      expect(pageOf(big, down, 50)).toBe(2)
      expect(pageOf(big, step(big, down, -1), 50)).toBe(1)
      expect(step(big, key(119), 1)).toBe(key(119)) // the last pair of the last page stays put
    })

    it('every pair is on its own page at every page size', () => {
      for (const size of PAGE_SIZES)
        for (let i = 0; i < big.length; i++) expect(pageRows(big, pageOf(big, key(i), size), size).some((r) => pairKey(r) === key(i))).toBe(true)
    })

    it('a Swap that re-sorts the list moves the pair to its new page', () => {
      const g = (i: number, o: Partial<Row> = {}) => row({ group_id: i, rel_path: `p${i}`, keeper: `k${i}`, cosine: 0.8 + i / 1000, ...o })
      const before = [...Array.from({ length: 100 }, (_, i) => g(i)), row({ group_id: 49, rel_path: 'b49', keeper: 'k49', cosine: 0.95 })]
      const mine = pairKey(g(49))
      expect(pageOf(list(before, { kind: 'all' }, 4), mine, 50)).toBe(1) // the last row of page 1
      // Swap in group 49: p49 becomes the keeper, k49 the moved photo, and the group's other photo now matches less than anything
      const after = replaceGroup(before, 49, [g(49, { rel_path: 'k49', keeper: 'p49' }), row({ group_id: 49, rel_path: 'b49', keeper: 'p49', cosine: 0.5 })])
      const sorted = list(after, { kind: 'all' }, 4)
      expect(pairKey(g(49, { rel_path: 'k49', keeper: 'p49' }))).toBe(mine) // the pair keeps its key
      expect(pageOf(sorted, mine, 50)).toBe(2) // b49 sorts first and pushes it over the boundary
      expect(pageRows(sorted, 2, 50).some((r) => pairKey(r) === mine)).toBe(true)
    })
  })
})
