# Review Marks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Review, only moving down the list marks a pair reviewed, the ringed pair shows no "Reviewed" label, and the list header with the reviewed count stays pinned while the list scrolls.

**Architecture:** The marking rule lives in one pure function, `leave` in `ui/src/lib/review.ts`. It gains the list, so it can tell down from up, and `Review.svelte` passes it `shown`. The label is a one-condition change in `PairRow.svelte`. The pinned header is CSS on `.qhead`, plus a scroll padding on `.queue` so `scrollIntoView` keeps the ringed row clear of the header.

**Tech Stack:** Svelte 5, TypeScript, vitest (`npm test -w ui`), svelte-check (`npm run check -w ui`). Real-app checks use the Vite dev server's mock screens (`?screen=review&state=large`) in the browser pane, with `tampiEvidence()` and `tampiScrollTest()` from `ui/src/lib/evidence.ts`.

**Spec:** `docs/superpowers/specs/2026-12-20-review-marks-design.md`

## Global Constraints

- **Moving down marks.** Moving down the list marks the pair the ring leaves: ↓, a click on a pair further down, PgDn, or Next page.
- **Moving up marks nothing:** ↑, a click on a pair further up, PgUp, or Previous page.
- **K, S and Space** still mark the pair they act on.
- **Skipped pairs stay unmarked.** Pairs skipped by a click stay unmarked.
- **Marks are never removed by going back up.** A regroup still clears them, as today.
- **The ringed row** shows in full colour with no "Reviewed" label. The label and the grey return once the ring moves off it.
- **The list header stays pinned:** title, "N of M reviewed" and Per page stay at the top of the list while it scrolls.
- **Anti-goal: the header never hides the ringed row.** After ↑, ↓ or a Swap, the ringed row scrolls into view below the header, never under it.
- **README and `.github/release-notes.md`** say "moved down past" where they now say "moved past".

## Review Focus

1. **↑ at the top of the visible list.** The ringed row must land fully below the pinned header, not under it. This is Task 2, step 3.
2. **↓ onto the first row of the next page.** The page change resets `scrollTop` to 0, and the header must not cover that first row. This is Task 2, step 3.
3. **Light and dark themes.** Rows must not show through the pinned header in either: its background must match what sits behind the rows. This is Task 2, step 4.
4. **The narrow layout (container width under 700 px).** The header must stay one pinned block, and its Per page control must still work. This is Task 2, step 4, at 1024x700.
5. **Keep both on the last pair of a list that empties** (`to === null`). It must still mark the pair. This is Task 1, step 1.

---

### Task 1: The marking rule and the label

**Files:**
- Modify: `ui/src/lib/review.ts` (`leave`)
- Modify: `ui/src/lib/review.test.ts` (the `leave` test)
- Modify: `ui/src/screens/Review.svelte` (`moveTo` and `mark` pass `shown`)
- Modify: `ui/src/components/PairRow.svelte` (no label on the ringed row)
- Modify: `README.md`, line 37, and `.github/release-notes.md`, line 7 ("moved past" → "moved down past")

**Interfaces:**
- Produces: `leave(seen: Set<string>, rows: Row[], from: string | null, to: string | null): Set<string>`. It marks `from` only when `from` is in `rows`, and either `to` is null or `to` is in `rows` at a higher index than `from`. Otherwise it returns `seen` itself, the same object. It never mutates `seen`.

- [ ] **Step 1: Write the failing test.** Replace `it('leave marks the pair the ring left', …)` in `ui/src/lib/review.test.ts` with `it('leave marks the pair the ring left going down', …)`, built on three rows `r = [row(…), row(…), row(…)]` with distinct `group_id`/`rel_path` and `k = r.map(pairKey)`:
  ```ts
  const none = new Set<string>()
  const one = leave(none, r, k[0], k[1])
  expect([...one]).toEqual([k[0]])                       // ↓ marks the pair left
  expect(none.size).toBe(0)                              // a new set, so Svelte sees it
  expect(leave(none, r, k[1], k[0])).toBe(none)          // ↑ marks nothing
  expect(leave(none, r, k[0], k[2])).toEqual(new Set([k[0]])) // a click further down marks only the pair left
  expect(leave(none, r, k[2], k[0])).toBe(none)          // a click further up marks nothing
  expect(leave(one, r, k[0], k[1])).toBe(one)            // already marked: the same set
  expect(leave(one, r, k[1], k[0])).toBe(one)            // going back up never unmarks
  expect(leave(none, r, k[0], k[0])).toBe(none)          // clicking the ringed pair again
  expect(leave(none, r, null, k[0])).toBe(none)          // no ring yet
  expect(leave(none, r, k[2], null)).toEqual(new Set([k[2]])) // K/S/Space, or a list emptied by them
  expect(leave(none, r, 'gone', k[1])).toBe(none)        // a pair not in the list
  ```
- [ ] **Step 2: Run it.** Run `npm test -w ui -- review`. It should fail, with type errors or wrong results from the old three-argument `leave`.
- [ ] **Step 3: Implement the new `leave`** in `ui/src/lib/review.ts` to the signature above. Update its doc comment to state the down-only rule.
- [ ] **Step 4: Update the call sites** in `ui/src/screens/Review.svelte`:
  - `moveTo` calls `leave(seen, shown, cursor, key)`.
  - `mark` calls `leave(seen, shown, pairKey(r), null)`.
  - Update the comment above `moveTo` to say moving down marks and moving up does not.
- [ ] **Step 5: Hide the label on the ringed row.** In `ui/src/components/PairRow.svelte`, show the "Reviewed" label only when `seen && !cur`. The grey already skips the ringed row in `app.css` (`.row.seen:not(.cur)`), so leave the CSS alone.
- [ ] **Step 6: Update the user-facing text.** In `README.md` and `.github/release-notes.md`, "moved past" becomes "moved down past". Change nothing else in those lines.
- [ ] **Step 7: Run all the checks.** Run `npm test -w ui` and then `npm run check -w ui`. Both must pass with no new warnings.

### Task 2: The pinned header

**Files:**
- Modify: `ui/src/app.css` (`.qhead`, `.queue`)

**Interfaces:**
- Consumes: none. This is CSS only, and it is independent of Task 1.

- [ ] **Step 1: Pin the header.**
  - Make `.qhead` `position: sticky`, `z-index: 1`, with `background: var(--bg)`. That is the colour behind the rows: `.queue` has no background of its own, so `body`'s shows.
  - Turn its bottom `margin` into `padding`, so rows don't show in the gap under it.
  - `.queue` has `padding-top: 16px`. Pick `top` (likely `-16px`) so the header sits flush with the top of the scroll area, with no strip of rows above it. Confirm this by measurement in step 3.
- [ ] **Step 2: Keep the ringed row clear of the header.** Give `.queue` a `scroll-padding-top` equal to the header's height plus its padding, so `scrollIntoView({ block: 'nearest' })` in `reveal()` stops below the header. If the header's height varies with the layout, a value from the measured height at 1024x700 and at 1440x900 is acceptable. Say in a one-line comment why it is there.
- [ ] **Step 3: Measure it in the browser pane.**
  - Start the Vite dev server (`npm run dev -w ui`, port 5173) and open `http://localhost:5173/?screen=review&state=large`.
  - Scroll `.queue` to the middle. Then check:
    - `qhead.getBoundingClientRect().top` equals `queue.getBoundingClientRect().top` (±1 px), and the header text "of … reviewed" is visible.
    - After 30 presses of ↓, and after ↑ pressed until the ring is at the top of the visible list, `.row.cur`'s `top` is at least `.qhead`'s `bottom`, every time.
    - On the first row of a new page reached with ↓, the same holds.
  - Record each number.
- [ ] **Step 4: Run the existing UI checks.** Run `tampiEvidence()` on `?screen=review` and on `?screen=review&state=large`, at 1440x900 and 1024x700, in light and dark. Every check must pass, as recorded in `docs/ui-evidence.md`. Also run `tampiScrollTest()` at 1440x900 and compare it with the last recorded result. Take a screenshot of the scrolled list in light and in dark.
- [ ] **Step 5: Check the marking rule in the same page.** Press ↓ ↓ ↑. The header reads "2 of N reviewed", not 3. The ringed row has no "Reviewed" label. The two rows above it are grey and say Reviewed.

### After the tasks (owner's OK at each step)

1. Commit on `release-1.1.0`, by path, with the design and this plan.
2. Push, and tag `v1.1.0-rc.4`.
3. On Windows: install rc.4 and check Review with a real folder, including the icon checks from rc.3.
4. The owner's Mac check runs on rc.4.
5. Record the results in `docs/release-checks.md` under v1.1.0-rc.4.
