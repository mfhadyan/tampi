# Review: a count that stays in view, and marks that follow the way down

Approved by the owner on 2026-12-20. It lands in 1.1.0 as rc.4, on PR #13.

## Why

The owner reviewed pairs in 1.1.0 and hit two problems with the reviewed marks added in #12:

1. **The count scrolls away.** "N of M reviewed" sits in the list header, which scrolls away with the pairs, so after a few rows the count is out of sight.
2. **Marks happen in both directions.** A pair is marked as soon as the ring leaves it, in any direction. Going back up to re-check a pair therefore marks the pair you were on, even if you had not finished it. The pair you go back to also shows "✓ Reviewed" while you look at it again.

The count is the owner's progress down the list. Going back up means double-checking, not finishing.

## Goals

- **The count stays in view.** The list header (title, "N of M reviewed", Per page) stays pinned at the top of the list while it scrolls.
- **Only moving down marks a pair.** Moving down the list marks the pair the ring leaves: ↓, a click on a pair further down, PgDn, or Next page. Moving up marks nothing: ↑, a click on a pair further up, PgUp, or Previous page. K, S and Space still mark the pair they act on. Pairs skipped by a click stay unmarked.
- **A re-checked pair stays reviewed.** Going back up never removes a mark, so the count never drops because you looked back.
- **The ringed pair shows in full.** It has full colour and no "Reviewed" label. The label and the grey come back once the ring moves off it.

## Non-goals

- A way to unmark a pair.
- Keeping marks across a regroup or between sessions. Both are unchanged: a regroup clears them, and they last only while Review is open.
- Moving the count anywhere other than the list header.

## Anti-goal

A pinned header must never hide the ringed pair. After ↑ or ↓ the ringed row scrolls into view below the header, never under it.

## Approaches

The owner was shown the design whole and approved it. These were considered:

- **(picked) Mark only when moving down, and pin the header.** It is a small change and matches how the list is read, top to bottom.
- **Re-checking resets a mark until you pass the pair again going down.** Rejected by the owner: the count would drop each time you look back.
- **A high-water mark, where everything above the furthest point reached counts as reviewed.** Rejected because a click far down would count the skipped pairs as reviewed.
- **Move the count to the top bar or the footer.** Not needed: pinning the header keeps the count beside the list it counts, and keeps Per page in reach.

## What changes

- **`ui/src/lib/review.ts` `leave`:** marks `from` only when `to` lies below it in the list. An emptied list, `to === null`, still marks. The unit tests change with it.
- **`ui/src/screens/Review.svelte`:** passes the list to `leave`.
- **`ui/src/components/PairRow.svelte`:** hides the "Reviewed" label on the ringed row.
- **`ui/src/app.css`:** makes `.qhead` sticky, with a background, and keeps the ringed row clear of it when it scrolls into view.
- **README and `.github/release-notes.md`:** "moved past" becomes "moved down past".

## Checks

- Unit tests for the new rule.
- Then a run of the real app on a test folder, proven by screenshots:
  - the count stays visible after scrolling;
  - ↑ leaves the pair you were on unmarked;
  - the ringed row never sits under the header.
- Then rc.4, with an install-and-look on Windows. The owner's Mac check moves to rc.4.
