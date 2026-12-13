# UI evidence

Every UI rule in `docs/superpowers/specs/2026-11-30-desktop-ui-design.md` is proven by a measurement, not by looking. The checks live in `ui/src/lib/evidence.ts` (dev only, never in a production build). `tampiEvidence()` measures the current screen; `tampiEvidence.focused()` reads the focus outline after a real Tab press; `tampiScrollTest()` scrolls Review's list.

How to run (Tasks 9, 10, 12 and 13 repeat it on their screens):

1. `npm run dev -w ui`, open `http://localhost:5173/?screen=<name>` in the browser pane (the dev mock answers every command).
2. At 1440x900 and 1024x700, light and dark, run `await tampiEvidence()`. Every check must pass.
3. Press real Tab keys through the screen and read `tampiEvidence.focused()` at each stop.
4. Record the numbers here in the Chromium column. WebView2 and WKWebView come from the real app (`Ctrl+Shift+E` writes `target/ui-evidence/<screen>-<scheme>-<w>x<h>-<engine>.json` in a debug build). Task 14 drove the WebView2 window through the Chrome DevTools Protocol (`scripts/webview2-cdp.mjs`). The WKWebView column is from the owner's Mac run (`docs/app.md`, "The macOS check"); how it was run is under "WKWebView, the real app (macOS)" at the end.
5. A failing check is fixed. If the fix changes the approved look, it is listed under "Changed by measurement".

Numbers only. No screenshots of real photos are committed.

## Kit (shared controls, Task 8)

`?screen=kit`: Info at the top edge, at the right edge, at the bottom edge and inside a scrolling panel; two Segmented controls; a select; a folder field; buttons, tags and a Confirm dialog.

Chromium: the browser pane (Chrome 156, device pixel ratio 1.25). Each cell is the result in the four runs: 1440x900 light, 1440x900 dark, 1024x700 light, 1024x700 dark. The number in brackets is how many elements the check measured (the same in all four runs unless two are given). A check that measures nothing does not pass; one with no subject on a screen (no tips, no segmented control, no `.field`) reports `applies: false` and does not pass either. The run is good when `ok` is true: every check passed or does not apply.

| Check | Chromium (pane) | WebView2 | WKWebView |
|---|---|---|---|
| segments (equal segment widths, within 1px) | pass x4 [2 fieldsets] | pass x4 [2] | fail x4 [2]; after the fix pass x4 [2] |
| controls (four `.field` controls: same left edge, 264 +/- 1px) | pass x4 [4 fields] | pass x4 [4] | pass x4 [4] |
| nowrap (labels, buttons, tags, headings on one line) | pass x4 [26 elements] | pass x4 [26] | pass x4 [27] |
| sizes (targets >= 30px, buttons and selects >= 36px) | pass x4 (buttons 36px, info 30px, segments 30px) [25 elements] | pass x4 [25] | pass x4 [26] |
| contrast-text (>= 4.5:1, 3:1 large) | pass x4 (lowest 4.72 light, 6.68 dark) [42-43 text elements, colours read through alpha, oklab, lab and display-p3] | pass x4 [42] | pass x4 [43] |
| contrast-edges (control borders >= 3:1) | pass x4 (3.28 light, 4.38 dark) [17 elements] | pass x4 [17] | pass x4 [17] |
| tooltips (hover, focus, Esc, in view, not covered, hoverable; 12 tips) | pass x4 [12 tips; also 9 gap points each] | pass x4 [12 tips] | pass x4 [12 tips] |
| motion (reduced-motion rule) | pass x4 [1 rule] | pass x4 [1] | pass x4 [1] |
| layout (no horizontal scroll) | pass x4 [1 page] | pass x4 [1] | pass x4 [1] |

WebView2: `?screen=kit` loaded in the real app's window (Task 14, set up as described there), focus emulated so the tooltips' focus events were native.

WKWebView: `?screen=kit` loaded in the real app's window on the Mac (see the end of this file). `segments` failed in all four runs on the Speed group: its labels measured 78.8 / 78.8 / 96.5 px (Fast, Light, Background), so Background was 17.7 px wider than the others. The second group passed, and so did the other eight checks. After the fix ("Changed by measurement", item 13) all nine pass x4.

Tab walk (real key presses, 1440x900 dark and light): 19 stops. Info buttons (11), both segmented groups (2, outline drawn on the label), the select, the three buttons, the bottom Info, then wrap. Every stop has a solid outline of 3 device pixels (`2.4px` at device pixel ratio 1.25, which is 3px floored to whole device pixels); every open tip lay inside the window.

The `tooltips` run in a pane that does not hold keyboard focus dispatches focus and blur events itself (the result then carries a `note`). The numbers above are from runs where the page had real focus, so those events were native.

Hoverable tooltip (real pointer, 1440x900 light): hover over the bottom-edge button, then a point in the 10px gap beside the arrow, then a point in the tip: the tip stayed open at each step, and closed when the pointer moved away. Without the transparent bridge (`.tip::before`) the `tooltips` check fails 72 gap points; with it, none.

Focus ring on a segmented control (real Tab press): the clipped radio reports no outline, so `focused()` measures its label (solid 2.4px). With the label rule removed it reports `none` and fails.

Confirm dialog (real clicks and keys): Esc resolves false, Cancel resolves false, the confirm button resolves true, three opens in a row.

Teeth: with `.lab` allowed to wrap and `.btn` min-height cut to 20px, `nowrap` and `sizes` fail and name the elements. With `--edge` set back to `--line`, `contrast-edges` fails on every control (see below).

Empty screens (`?screen=home`, before Task 9): `ok` is false (nowrap, sizes and contrast-text measured 0; segments, controls, contrast-edges and tooltips do not apply). Only motion and layout pass.

## Home, Setup, Scanning, Review, Done

One table per screen, filled in by Tasks 9, 10, 12 and 13 with the same nine checks (Review also: every `.ph` at least 200px wide, and the scroll test).

| Screen | Checks | Chromium | WebView2 | WKWebView |
|---|---|---|---|---|
| Home | all nine | Task 9 (below) | pass x4, 2 states (Task 14, below) | layout failed x4; after the fix pass x4 (macOS, at the end) |
| Home, Licenses dialog (`?screen=home&state=licenses`) | all nine | pass x4 (v1 release Task 3, below) | pass x4 (v1 release Task 3, below) | layout failed x4; after the fix pass x4 (macOS, at the end) |
| Setup | all nine | Task 9 (below) | pass x4 (Task 14, below) | segments failed x4; after the fix pass x4 (macOS, at the end) |
| Scanning | all nine | Task 10 (below) | pass x4, 4 states (Task 14, below) | pass x4, 3 states (macOS, at the end) |
| Review | all nine, `.ph` >= 200px | Task 12 (below) | pass x4, 5 states; the scroll test fails at 1280x800 (Task 14, below); in pages: pass x4, 4 page states (Task 15, below) | segments failed x4 in 2 of 3 states; after the fix pass x4 in all 3 (macOS, at the end) |
| Done | all nine | Task 13 (below) | pass x4, 3 real states and 3 mock states (Task 14, below) | pass x4, 3 states (macOS, at the end) |

WKWebView failures in the release check, in all four runs of each state (both fixed since, see "Changed by measurement", item 13):
- Home, with and without the Licenses dialog, `layout`: the page was 1,456 px wide, so it scrolled sideways at 1280 and at 1024. Its Recent list held a folder with a long path, and that line ran past the window's right edge instead of ending in an ellipsis. The WebView2 runs had short recent paths. Chromium does the same with a long path: 1,568 px at 1024x700.
- Setup, `segments`: the Mode group measured 78.8 / 78.8 / 96.5 px (Fast, Light, Background).
- Review and Review with LargeView open, `segments`: the Sensitivity group measured 79.8 / 82.4 / 79.8 px with Balanced checked; the checked label is bold. With Strict checked (the Discard question) it passed.
- Chromium on the same Mac measured the same widths, so the cause is the Mac's system font, not WebKit: the font stack starts with Segoe UI, which a Mac does not have.

### Home and Setup (Task 9)

`?screen=home`, `?screen=home&state=missing` (a recent folder that is gone), `?screen=home&state=nomodel`, `?screen=setup`, `?screen=setup&state=desterr` (Change was clicked, the folder check refuses), `?screen=setup&state=noimages`. Chromium (browser pane, Chrome 156, device pixel ratio 1.25), each in the four runs 1440x900 and 1024x700, light and dark. Every cell is pass x4; `[n]` is how many elements the check measured (the same in all four runs). `applies: false` is a check with nothing to measure there; every run had `ok: true`.

| Check | Home | Home, missing recent | Home, no model | Setup | Setup, destination error | Setup, no images |
|---|---|---|---|---|---|---|
| segments | n/a | n/a | n/a | pass x4 [2] | pass x4 [2] | pass x4 [2] |
| controls (264 +/- 1px, one left edge) | n/a | n/a | n/a | pass x4 [4] | pass x4 [4] | pass x4 [4] |
| nowrap | pass x4 [4] | pass x4 [7] | pass x4 [4] | pass x4 [15] | pass x4 [15] | pass x4 [15] |
| sizes | pass x4 [4] | pass x4 [6] | pass x4 [4] | pass x4 [26] | pass x4 [26] | pass x4 [20] |
| contrast-text | pass x4 [8] | pass x4 [9] | pass x4 [8] | pass x4 [37] | pass x4 [38] | pass x4 [25] |
| contrast-edges (incl. `.drop`) | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [10] | pass x4 [10] | pass x4 [10] |
| tooltips | n/a | n/a | n/a | pass x4 [5 tips] | pass x4 [5 tips] | pass x4 [5 tips] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |

Disabled controls (Open folder without a model, Scan with 0 images, the Missing recent) are exempt from `contrast-text` by the check's design (WCAG 1.4.3 exempts inactive components). The Home drop-over state (`.drop.over`, accent border on `--accent-soft`) also passed all checks, run by adding the class by hand.

Fix round 1 (2026-12-01): Home now reports `data-ready` only after `model()` and `recent()` settle, and every Home run waited for it (2 recents measured). Re-run in the four runs, all pass x4 and `ok: true`: Home (nowrap 4, sizes 4, contrast-text 8, contrast-edges 1), Home with no model (both recents disabled; nowrap 4, sizes 4, contrast-text 4, contrast-edges 1), Setup (unchanged: 15, 26, 37, 10, tooltips 5), and a new state `?screen=setup&state=footererr` (one-line error in the Setup footer; nowrap 15, sizes 26, contrast-text 38, contrast-edges 10, tooltips 5).


Tab walk, Setup (real key presses, 1440x900 dark): 19 stops, every one solid 2.4px (3 device pixels at ratio 1.25): Classes info, Select all, None, six class checkboxes, then Sensitivity info, its radio group (outline on the checked label), Keep info, the select, Mode info, its radio group, Move to info, Change, then Back and Scan. Home, missing-recent state (1440x900 light): Open folder, the two live recents (the Missing one is disabled and skipped), Remove: 4 stops, all solid 2.4px.

Arrow keys on the radio groups (real key presses): Sensitivity Balanced -> Right -> Loose, Left twice -> Strict; Mode Fast -> Right -> Background (the hint's estimate changes from about 11 min to about 19 min), Left -> Fast.

The tooltips check ran in a pane without document focus (the result carries a note); the Tab walk above covers real focus.

### Scanning (Task 10)

`?screen=scanning&state=slow` (about 48 s of scan, so every state can be held), `?screen=scanning&state=comparing` (stays in Comparing), plus `scanerr` and `reviewerr` for the error paths. Chromium (browser pane, Chrome 156, device pixel ratio 1.25), each state in the four runs 1440x900 and 1024x700, light and dark. Every cell is pass x4 and every run had `ok: true`; `[n]` is how many elements were measured. `n/a` is a check with nothing to measure on this screen (segments, controls, tooltips).

| Check | Scanning | Scanning, paused | Cancel dialog open | Comparing |
|---|---|---|---|---|
| nowrap | pass x4 [6] | pass x4 [6] | pass x4 [8] | pass x4 [5] |
| sizes | pass x4 [4] | pass x4 [4] | pass x4 [8] | pass x4 [4] |
| contrast-text | pass x4 [7] | pass x4 [7] | pass x4 [11] | pass x4 [4] |
| contrast-edges | pass x4 [1] | pass x4 [1] | pass x4 [2] | pass x4 [1] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |

Comparing has both footer buttons disabled (nothing to pause or cancel once extraction is done), which is why `contrast-text` measures 4 there: disabled controls are exempt. The `nowrap` check now also measures `.big` and `.meta span`, so the counter and the meta line are in it.

Measured by hand in the same runs (WCAG 1.4.11, 3:1): progress fill on its track 4.02 (light) and 6.32 (dark); fill on the window 4.79 and 9.52; the accent outline on the newest strip image on the window 4.79 and 9.52. No horizontal scroll (`scrollWidth` = `innerWidth`) in any run.

Fix round 1 (2026-12-01): the numbers above first ran with a strip of unloaded images (the mock's `last` path had an escaped `$`, so no thumbnail loaded, and the accent outline was measured on broken images). The mock now serves a flat placeholder per path, and all four runs were repeated for Scanning, Scanning paused and the Cancel dialog: identical results, every check pass x4, `ok: true`. With the strip filled: 7 images, 7 distinct sources, all loaded (`naturalWidth > 0`), the first 6 at opacity 0.6 and the newest, last in the row, at opacity 1 with a 2px accent outline; fill and outline contrast unchanged (4.79 light, 9.52 dark).

Tab walk (real key presses, 1440x900 dark): Cancel, Pause (2 stops, then focus leaves the page), both solid 2.4px (3 device pixels). With the Cancel dialog open (after more than 10 s): focus starts on Keep scanning (the safe choice), Tab goes to Stop, both solid 2.4px; Esc keeps scanning and focus returns to Cancel.

### Review (Task 12)

`?screen=review` (6 look-alikes, 6 matching-pixel pairs, 3 Check rows; group 1 holds two of the Check rows, so a Swap there makes them move), `?screen=review&state=empty` (no pairs at Balanced or Strict; Loose brings them in), `?screen=review&state=large` (1,759 generated pairs, a third of them look-alikes, flat placeholder images), `?screen=review&state=applyerr` (Move fails), `?screen=review&state=slowedit` (Keep both and Swap answer after 800 ms). Chromium (browser pane, Chrome 156, device pixel ratio 1.25), each state in the four runs 1440x900 and 1024x700, light and dark, every run with document focus (tooltips natively focused). Every cell is pass x4 and every run had `ok: true`; `[n]` is how many elements were measured.

| Check | Review | LargeView open | Discard dialog open | Empty |
|---|---|---|---|---|
| segments | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| controls | n/a | n/a | n/a | n/a |
| nowrap | pass x4 [38] | pass x4 [41] | pass x4 [40] | pass x4 [8] |
| sizes | pass x4 [29] | pass x4 [31] | pass x4 [33] | pass x4 [11] |
| contrast-text | pass x4 [93] | pass x4 [100] | pass x4 [98] | pass x4 [23] |
| contrast-edges (incl. `.rest`) | pass x4 [18] | pass x4 [19] | pass x4 [19] | pass x4 [3] |
| tooltips | pass x4 [3 tips] | n/a (page behind the modal is inert) | n/a (same) | pass x4 [1 tip] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout (no horizontal scroll; every `.ph` >= 200px) | pass x4 [13: page + 12 `.ph`] | pass x4 [13] | pass x4 [13] | pass x4 [1: page] |

Edited rows (K on the first pair, then the down arrow and S on the group with two Check rows: a Stays tag, a "Move it" button, the swap note), 1440x900 light and 1024x700 dark: all nine pass, `ok: true` (nowrap 46, sizes 33, contrast-text 113, contrast-edges 22, tooltips 3, layout 17).

Narrowest photo (`.ph`): 464.6px at 1440x900, 256.6px at 1024x700. At 1024x700 the queue is 799px wide (content about 755px), so the `@container (width < 700px)` rule does not fire there: rows keep three columns (256.6 / 256.6 / 200px). The rule stays for narrower panes.

Measured by hand, light / dark: Move tag 4.72 / 6.68, Keep tag 6.26 / 7.58, Stays tag 6.66 / 7.62, look-alike similarity and the swap note (accent on the card) 5.61 / 8.14, rest line text 5.69 / 8.91, rest line dashed edge 3.28 / 4.38, current-row ring against the queue 5.21 / 8.79.

The checks changed in three places this task (`evidence.ts`): `.rest` is in `contrast-edges`; `tooltips` skips tips behind an open modal `<dialog>` (the page behind it is inert, so they cannot be hovered or focused; with LargeView or the discard dialog open it reports `applies: false`); `layout` accepts no `.ph` only when the queue shows "No duplicates found.".

Keyboard alone (real key presses, 1440x900, dev mock):
- Down, down, up moves the ring one pair at a time; the ring row stays in view (also after a Swap moves the pair from 2nd to 4th place, and at the last row).
- K: the photo turns grey with a Stays tag, the button reads "Move it", the top bar goes from 12 to 11 to move, the footer shows "1 kept back" and "Move 11 files". K again restores all of it.
- S (group 1): "2 more in this group now move", 12 to 14 to move, 3 stay to 1 stay, Look-alikes 6 to 8 (the two rows that now move are look-alikes); the ring follows the pair. S again restores the counts; the note then reads "2 in this group now stay".
- Space opens LargeView with focus on Close (solid 2.4px); Tab stays on Close; the down arrow while it is open does nothing; Esc closes it and the keys work again. Each image 469x495px at 1024x700, `object-fit: contain`.
- Space on a button focused by the keyboard (its ring shows) presses that button. K and S act on the current pair; focusing a row's button makes that row current. (Changed in fix round 1, below.)
- Sensitivity with an edit: the right arrow on the radio group asks "Discard 1 change?" with focus on Keep editing. Enter or Esc: the radio and its focus go back to Balanced and the edit stays. Discard: the control, Back, Move, the sidebar and the row buttons are disabled while it regroups; then 9 groups · 9 to move at Strict (no "stay" and no *i* for it), the ring on the first pair, kept back cleared, focus on the checked radio. Without edits it regroups at once.
- Back with an edit (a Swap counts as one change) asks the same; Esc stays on Review with focus on Back; Discard goes to Setup.
- Move: "Moving…", every Review button disabled (22 of 22), then Done. With `state=applyerr`, Done with the error and no result.
- Empty: "No duplicates found." and New scan; "Move 0 files" disabled; Loose lists 12 pairs without asking.

Tab walk (real key presses, 1440x900 light): 25 stops, every one solid 2.4px (3 device pixels at ratio 1.25): Back, the stay *i*, the sensitivity *i*, the radio group (outline on the checked label), the 7 sidebar entries, the Look-alikes *i*, Keep both and Swap on each of the 6 rows, Show them, Move 12 files. Each *i* opened its tip on focus.

Fix round 1 (2026-12-01):
- **Space and the ring could disagree.** A click focuses a button without a ring, and ↑/↓ moved the ring but not the focus, so Space pressed the clicked button on a row that was out of sight. Now ↑/↓ lets go of a focused button, and Space presses a button only when focus came from the keyboard. After a click, Space views the ringed pair. `:focus-visible` cannot tell the two apart: Chromium starts matching it on the keydown itself, so a click marks pointer focus until the next key. Both rules are in `keys.ts` with table tests. Real clicks and keys at 1440x900:
  - click Keep both on pair 1, then ↓ ↓ Space: LargeView for the ringed pair 3, and pair 1 stays kept;
  - click Swap on group 1's pair (note shown, 13 to move), then ↓ Space: LargeView for the ringed pair, no second swap;
  - click Keep both on pair 2, then Space at once: LargeView for pair 2, still kept;
  - click All pairs, then Space: LargeView for the ringed first pair, still on All pairs;
  - click All pairs, then ↓ ↓ ↓ Space: LargeView for pair 4, with the scroll kept (1,242px) and not reset;
  - Tab to Keep both (solid 2.4px ring), then Space: pressed; then ↓ Space: LargeView for the next pair;
  - Tab to Back, then Space: pressed ("Discard 2 changes?").
- **A click on a half-visible row was lost.** Focusing a row's button selects the row, and the scroll that brings the ring row into view moved the button between mousedown and mouseup, so the click never fired (Swap on pair 2 did nothing). The scroll now runs only after ↑/↓ and after a Swap moves the pair, never on a click.
- **An edit in flight was lost without asking** (R12). With `state=slowedit`, K and then Strict clicked 47 ms later: the prompt "Discard 1 change?" appears at 828 ms, once the edit has landed, and Esc keeps it ("1 kept back"). K and then Back clicked 45 ms later: "Discard 2 changes?". The pre-fix code, run the same way, regrouped at once with no prompt and lost the edit. Move also waits for an edit in flight.
- Re-run of `tampiEvidence()` on Review, 1440x900 and 1024x700, light and dark: every run `ok: true`, with the same counts (nowrap 38, sizes 29, contrast-text 93, contrast-edges 18, tooltips 3, layout 13; `.ph` 464.6px and 256.6px).

Showing All pairs on the 1,759-pair list: 361ms from the click to the next frame (1,759 rows, 3,518 images in the DOM).

**Scroll test** (`tampiScrollTest()` on All pairs, 1,759 pairs, 1440x900 dark, pane visible, 2,000 px/s): 13,763 frames, **p50 27.6ms, p95 69.7ms, maxBlankMs 7.1ms**, 3,518 images seen, 872,098px scrolled, reached the bottom. The p95 rule (<= 33ms) fails here; maxBlankMs passes. The pane cannot meet the rule on its own: a bare scroller of 1,759 plain boxes, no app code, measured p50 37.1-37.6ms and p95 44.7-49ms in the same pane at the same speed. Probes in the pane (8 s slices at the pane's own size, 736x630): the app as built p50 63-82ms, p95 79-103ms; with images hidden p50 70ms, p95 99ms (images are not the cost); with `content-visibility` off (every row rendered, 465ms extra to render them) p50 42ms, p95 53.5ms. So in this pane `content-visibility: auto` costs more per frame than it saves. The binding run is Task 14's, in WebView2 on real photos; if it fails there, the options are the design's thumbnail cache (M4) or dropping `content-visibility` for a windowed list. The scroll test now reads the list's bottom every frame: rows grow from their 320px placeholder as they render, and with the bottom read once the test stopped at about 70% of the list and still reported `reachedBottom`.

### Done (Task 13)

`?screen=done` (after a move), `&state=skips` (300 skipped files; Undo then returns 120 skipped), `&state=failed` (no result, the error line), `&state=warning`. Undo's dialog and the after-undo state are reached by real clicks; the close prompt by `?screen=review`, Keep both on the first pair, then `tampiClose()` (the dev mock cannot fire a window close event). Chromium (browser pane, Chrome 156, device pixel ratio 1.25), each state in the four runs 1440x900 and 1024x700, light and dark. Every cell is pass x4 and every run had `ok: true`; `[n]` is how many elements were measured. `n/a` is a check with nothing to measure here (segments, controls, tooltips).

| Check | After a move | With 300 skipped | After a failed move | After an undo (120 skipped) | Undo dialog open | Close prompt (Review) |
|---|---|---|---|---|---|---|
| nowrap | pass x4 [4] | pass x4 [5] | pass x4 [3] | pass x4 [5] | pass x4 [7] | pass x4 [40] |
| sizes | pass x4 [6] | pass x4 [6] | pass x4 [4] | pass x4 [6] | pass x4 [10] | pass x4 [33] |
| contrast-text | pass x4 [5] | pass x4 [606] | pass x4 [4] | pass x4 [245] | pass x4 [607] | pass x4 [98] |
| contrast-edges | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [2] | pass x4 [19] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [13] |

The skipped list scrolls inside the page: 300 rows, scroll height 10,079px in a 595px box at 1440x900; the button row ends at y = 852 of 900 (652 of 700 at 1024x700), so Scan again, Open folder and Undo stay in view. Undo asks first (focus on Cancel); a second click while the dialog is open or Undo is running starts nothing (two programmatic clicks: 1 `undo` call, 1 dialog). After the undo the big line reads "91 files restored", the list is Undo's own ("120 not restored"), Undo is disabled and Scan again leads. After a failed move the buttons are Undo (primary) and Open folder; after its undo they are Scan again (primary), Open folder and a disabled Undo. Scan again returns to Setup with the error line empty. The close prompt reads "Discard 1 change?" with focus on Keep editing; a second close request while it is open leaves one dialog.

Tab walk (real key presses, 1440x900 light, 300 skipped): the skipped list (a scrolling region, so a keyboard can scroll it), Scan again, Open folder, Undo: 4 stops, every one solid 2.4px (3 device pixels).

`npm run tauri dev` launched the app (compile, then `tampi-app.exe` running for about 60 s) with no panic. The real-window run (Move, Open folder, Undo, closing the window) is Task 14.

### WebView2, the real app (Task 14)

**How.** The app as `npm run tauri dev`, WebView2 158.0.4370.45 (Chromium 158), Windows 10, device pixel ratio 1.25. The data is a copy of the owner's dataset at first-pass size: 9,769 images in six classes (`Original images` with the 2,054 moved files put back). One copied duplicate was renamed `a b ü#%.jpg`. `scripts/webview2-cdp.mjs` drove the window through the Chrome DevTools Protocol:
- clicks and keys are trusted input events (`Input.dispatchMouseEvent`, `Input.dispatchKeyEvent`);
- 1440x900 and 1024x700 are emulated viewports, and light and dark are the emulated `prefers-color-scheme`;
- the scans ran in the release build (`npm run tauri dev -- --release`), because the debug build reads images about five times slower (see Data).

The window did not always hold the system focus. From Review on, the runs enable focus emulation, so focus events are native to the page and no result carries the "dispatched" note. `Ctrl+Shift+E`, pressed once as a key event on Home, wrote `target/ui-evidence/home-dark-1280x800-webview2.json`.

Every cell is pass x4 and every run had `ok: true`. `[n]` is how many elements the check measured, the same in all four runs. `n/a` is a check with nothing to measure there.

| Check | Home, no recent | Home, 1 recent | Setup | Scanning | Paused | Cancel dialog | Comparing |
|---|---|---|---|---|---|---|---|
| segments | n/a | n/a | pass x4 [2] | n/a | n/a | n/a | n/a |
| controls | n/a | n/a | pass x4 [4] | n/a | n/a | n/a | n/a |
| nowrap | pass x4 [2] | pass x4 [3] | pass x4 [15] | pass x4 [6] | pass x4 [6] | pass x4 [8] | pass x4 [5] |
| sizes | pass x4 [2] | pass x4 [3] | pass x4 [26] | pass x4 [4] | pass x4 [4] | pass x4 [8] | pass x4 [4] |
| contrast-text | pass x4 [4] | pass x4 [6] | pass x4 [37] | pass x4 [7] | pass x4 [7] | pass x4 [11] | pass x4 [4] |
| contrast-edges | pass x4 [1] | pass x4 [1] | pass x4 [10] | pass x4 [1] | pass x4 [1] | pass x4 [2] | pass x4 [1] |
| tooltips | n/a | n/a | pass x4 [5 tips] | n/a | n/a | n/a | n/a |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |

Scanning, Paused and the Cancel dialog were measured during a debug-build scan; the page is the same in both builds. The Home recent's thumbnail loaded (`naturalWidth` 1024). The Scanning strip showed 7 of 7 images loaded.

Comparing lasts about 1.5 s on this dataset (826.1 s to 827.5 s into the scan), less than four runs take. One scan caught 1440x900 light and dark and 1024x700 light. Its fourth run, 1024x700 dark, started after Review had opened, so it was missing.

Task 15 captured it in a fresh release-build scan (WebView2, `ds`, Fast): the view was set to 1024x700 dark before the scan began, the script polled every 30 ms, and `tampiEvidence()` ran the moment "Comparing" showed (886 s into the scan, and the same second the script saw it). `ok: true`: nowrap 5, sizes 4, contrast-text 4, contrast-edges 1, motion 1, layout 1, the same counts as the other three runs; segments, controls and tooltips do not apply to Scanning. Comparing is now measured in all four runs. (The first notes of Task 14's fix round also said it had caught this run twice, but the build ledger records it as not captured, so those two are not counted: the only measurement behind this cell is Task 15's.)

**Tips on Review during its first render (fix round 1).** Two runs had reported "focus did not open" on Review just after it opened. Both had a cause outside the app; neither was a page that was not ready.
- **Three tips, in two reports.** Two of the driver's clients ran `tampiEvidence()` at the same moment. A script I thought had ended was still connected, and both printed "comparing evidence" at 09:38:46. Two checks running together close each other's tips with their own Esc and blur, and their sizes and schemes cross (a run set to light reported dark). `scripts/webview2-cdp.mjs` now says to run one client at a time.
- **One tip, one client.** The window lost the system focus while the check waited on a focused *i*. WebView2 then blurs the focused button, and the app rightly closes its tip. The next tips ran without focus, which explains the run's note "focus and blur were dispatched". Reproduced on purpose: a second WebView2 window opened from that *i*'s focus handler gave exactly that result, one tip with "focus did not open" and the same note.
- **No app bug was found.** Review was measured the moment it opened in fresh scans: 3 runs with the old rows and 3 runs, without the system focus, with the new ones (below). Another 30 runs followed a regroup (Strict, Balanced, Loose), each re-rendering up to 2,149 rows, 18 of them without the system focus. All passed, with every tip measured.
- **What the check does now.** It reports the real cause: when the window loses focus during the wait, the failure reads "the window lost focus during the check; run it again", not "focus did not open". Each tooltip failure also names its *i* by its label. Shown by blurring the button as a focus loss does: the check reported the new message, and the next run passed.

Review on the real list (1,180 look-alikes, so 1,180 rows and 2,360 `.ph`):

| Check | Review | After Keep both and Swap | Discard dialog | LargeView open | Close prompt |
|---|---|---|---|---|---|
| segments | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| controls | n/a | n/a | n/a | n/a | n/a |
| nowrap | pass x4 [4,735] | pass x4 [4,735] | pass x4 [4,737] | pass x4 [4,738] | pass x4 [4,737] |
| sizes | pass x4 [2,378] | pass x4 [2,378] | pass x4 [2,382] | pass x4 [2,380] | pass x4 [2,382] |
| contrast-text | pass x4 [10,661] | pass x4 [10,663] | pass x4 [10,667] | pass x4 [10,670] | pass x4 [10,667] |
| contrast-edges | pass x4 [2,366] | pass x4 [2,366] | pass x4 [2,367] | pass x4 [2,367] | pass x4 [2,367] |
| tooltips | pass x4 [3 tips] | pass x4 [3 tips] | n/a (modal) | n/a (modal) | n/a (modal) |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout (every `.ph` >= 200px) | pass x4 [2,361] | pass x4 [2,361] | pass x4 [2,361] | pass x4 [2,361] | pass x4 [2,361] |

Done on the real move:

| Check | After the move | Undo dialog open | After Undo |
|---|---|---|---|
| nowrap | pass x4 [4] | pass x4 [6] | pass x4 [4] |
| sizes | pass x4 [6] | pass x4 [10] | pass x4 [6] |
| contrast-text | pass x4 [5] | pass x4 [6] | pass x4 [4] |
| contrast-edges | pass x4 [1] | pass x4 [2] | pass x4 [1] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] |

Done's other states cannot be made on purpose with real files. `?screen=done&state=…` renders them from the dev mock's data without any command, so they were measured in the real WebView2 too. Every cell is pass x4 and `ok: true`. With 300 skipped files: nowrap 5, sizes 6, contrast-text 606, contrast-edges 1. After a failed move: 3, 4, 4, 1. With a warning: 4, 6, 6, 1. motion and layout passed in all three.

**Tab walks** (real Tab presses). Every stop listed had a solid 2.4px outline (3 device pixels), and every *i* opened its tip inside the window.
- Setup (1440x900 dark): 19 stops, the same as Chromium. Then focus leaves the page.
- Scanning (paused): Cancel, Resume, then the page.
- Review (1440x900 light), the first 30 stops: Back, the stay *i*, the sensitivity *i*, the radio group (on the checked label), the 8 sidebar entries, the Look-alikes *i*, then Keep both and Swap down the rows.
- Done: Scan again, Open folder, Undo, then the page.

**The path with the mouse** (real clicks, 1440x900 light):
- Home: the recent folder opens Setup. Setup reads "9,769 images · about 14 min" for Fast, and "about 23 min" for Background.
- Scan: 13.8 min to Review (see Data).
- Review: 831 groups · 1,759 to move · 825 stay; Look-alikes 1,180; All pairs 1,759. That matches the first CLI pass exactly.
- The renamed file is a matching-pixel pair (cosine 0.99999964, Hamming 0). On All pairs its row showed both images loaded (`naturalWidth` 1024). Its URL is `…%5Ca%20b%20%C3%BC%23%25.jpg`.
- Keep both on the first look-alike: 1,758 to move, "1 kept back", and the photo shows Stays.
- Swap on a Leaf smut pair whose group had a Check row: the note reads "2 in this group now stay". Then 1,756 to move · 827 stay.
- Strict with those 2 edits asks "Discard 2 changes?" with focus on Keep editing. Esc puts the radio back on Balanced and keeps both edits.
- A click on a row, then Space: LargeView for that pair, focus on Close (solid ring), both images loaded, `object-fit: contain`. The down arrow does nothing while it is open; Esc closes it.
- The close prompt (`tampiClose()`, the same handler as the window's close event) asks "Discard 2 changes?". Keep editing has a solid ring; Esc keeps the edits.
- Move 1,756 files: Done in 8.2 s, "1,756 files moved · to D:\tampi-check\ds_duplicates · 8,013 images left".
  - On disk, `ds_duplicates` held 1,756 files and `ds` held 8,013.
  - The renamed file was in `ds_duplicates\Sheath blight`.
  - The kept-back photo and the swapped-in keeper stayed in `ds`.
  - The log and plan are in `ds_duplicates\.tampi`. Nothing new appeared in `ds`: no `.tampi` and no hidden file.
- Undo asks "Put back 1,756 files?". It restored 1,756 in 1.0 s; then Scan again is primary and Undo is disabled.
  - The tree was identical to the copy before the scan: all 9,769 paths and sizes, the renamed file included.
  - `ds_duplicates` then held only its `.tampi` (the log, now `.undone.csv`, and the plan).

A dialog opened by a click (Cancel on Scanning, Strict on Review, Undo on Done) focuses its safe button without a ring, because the focus came from a pointer. The first key shows the ring: Tab to Stop on the Cancel dialog drew it.

The protocol cannot drive four things: the native folder picker, dropping a folder from Explorer, Explorer opening from Open folder, and the window's own close button. They are the manual checks in `docs/app.md`, still to be done by hand.

**The path with the keyboard only** (trusted key events, no clicks):
- Done after the undo: Tab, Enter on Scan again; Setup.
- Setup: Tab to Back, Enter; Home.
- Home: Tab twice (Open folder, then the recent), Enter; Setup.
- Setup: Tab to the Mode group, the right arrow picks Background ("about 23 min"); Tab to Scan, Enter; Scanning.
- A first try was stopped from the keyboard: Tab to Cancel, Enter. That asked "Stop scanning?" with focus on Keep scanning; Tab to Stop, Enter; back to Setup.
- Review: the same counts as the mouse run (1,759 to move, 1,180 look-alikes).
  - Tab to All pairs, Enter: 276 ms to the next frame (1,759 rows, 3,518 images). The narrowest `.ph` is 464.6px at 1440x900, as in Chromium. Shift+Tab to Look-alikes, Enter.
  - Down, down, up moves the ring one pair at a time, and the ring row stays in view.
  - K: 1,758 to move and "1 kept back". K again: 1,759.
  - S: "2 in this group now stay", 1,757 to move · 827 stay, Look-alikes 1,178. S again: 1,759 · 825, and the note reads "2 more in this group now move".
  - Space: LargeView for the ringed pair, focus on Close with a solid ring. The down arrow does nothing while it is open. Tab from Close leaves the page, as Tab from the last control does on every screen in WebView2; nothing behind the dialog takes focus. Esc closes it.
  - Shift+Tab once reaches Move 1,759 files (solid ring). Enter: Done in 8.1 s, "1,759 files moved · 8,010 images left". That is the CLI's first pass exactly: 1,759 moved, 8,010 left.
- Done: Tab, Enter on Scan again; Setup. The left arrow on Mode picks Fast ("8,010 images · about 11 min"); Tab to Scan, Enter. This second pass is under Data.

### Review in pages (Task 15)

Owner decision, 2026-12-01: every Review list is paged (Look-alikes, All pairs, each class). Per page is a radio group (20, 50, 100; default 50) in the queue's header with its own *i*; Previous, "Page X of Y" and Next sit at the bottom of the list; PageUp and PageDown turn pages. A page holds at most 100 rows (200 `.ph`), so the endless-scroll test was not run again: the list it measured no longer exists.

**Chromium** (the pane, Chrome 156, device pixel ratio 1.25), the 1,759-pair mock (`?screen=review&state=large`: 587 look-alikes, so Look-alikes has 12 pages of 50, 6 of 100 and 30 of 20, and All pairs 36, 18 and 88). Every cell is pass in all four runs (1440x900 and 1024x700, light and dark), and every run had `ok: true`. `[n]` is how many elements the check measured. `controls` does not apply on Review. The narrowest `.ph` is 464.6px at 1440x900 and 256.6px at 1024x700 (the rule is 200px).

| Check | Look-alikes page 1, 50 per page (50 rows) | Page 1, 100 per page (a full page) | Look-alikes last page, 50 per page (37 rows, rest line shown) | All pairs last page, 100 per page (59 rows) |
|---|---|---|---|---|
| segments | pass x4 [2] | pass x4 [2] | pass x4 [2] | pass x4 [2] |
| nowrap | pass x4 [219] | pass x4 [419] | pass x4 [168] | pass x4 [255] |
| sizes | pass x4 [122] | pass x4 [222] | pass x4 [97] | pass x4 [139] |
| contrast-text | pass x4 [498] | pass x4 [948] | pass x4 [384] | pass x4 [578] |
| contrast-edges | pass x4 [107] | pass x4 [207] | pass x4 [83] | pass x4 [124] |
| tooltips | pass x4 [3 tips] | pass x4 [3 tips] | pass x4 [3 tips] | pass x4 [2 tips] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout (page, and `.ph` >= 200px) | pass x4 [101] | pass x4 [201] | pass x4 [75] | pass x4 [119] |

The new *i* is one of the three tips (sensitivity, look-alikes, per page); All pairs has two because its heading has no *i*. The pane had no system focus, so the tooltip check dispatched focus and blur (its note says so); the Tab walk below used real focus. Both new groups are in `segments` (2 fieldsets: Sensitivity and Per page) and the pager buttons in `sizes`; the rest line counts under `contrast-edges` only on the last page (83, against 107 on page 1 with 50 rows less).

**Real keys** (the pane, 1024x700 light):
- Tab from the top, each stop read with `tampiEvidence.focused()`: Back, the sensitivity *i*, the radio group (on Balanced), Look-alikes, All pairs, the 6 classes, the look-alikes *i*, the per-page *i*, then the per-page radio group on its checked label "50". Every stop had a solid 2.4px outline (3 device pixels) and `pass: true`.
- Shift+Tab from the top: Move 1,759 files, then Next, then Swap of the 50th row. Previous is skipped because it is disabled on page 1 (`disabled: true`).
- Down 49 times: the 50th pair of page 1 has the ring, in view, with the list scrolled 13,883px. Down once more: Page 2 of 12, ring on its first pair, list at the top, ring in view. Up once: Page 1 of 12, ring on the 50th pair, scrolled to 13,883px again, in view. So the ring, the page and the scroll all crossed the boundary by themselves, both ways.
- PageDown: Page 2, ring on the first pair, list at the top. PageDown twice more: Page 4. PageUp: Page 3. Every time the ring is on the page's first row and in view.
- K on the first row of page 3: the ring stays on that row, the button reads "Move it", "1 kept back", Move 1,758 files. S: the swapped pair moved from the 1st to the 3rd row of the same page (the mock re-sorts it), the ring followed it and scrolled it into view, and its note reads "1 more in this group now moves". S, K again: back to the 1st row, 1,759 files, no kept-back count.
- Next on the second-to-last page: Page 18 of 18 (All pairs, 100 per page), Next disabled, and keyboard focus moved to Previous instead of being lost. Previous back to page 1: Previous disabled, focus on Next.
- Per page changed from 50 to 20 on a pair that was on page 10 of 12: Page 23 of 30, the same pair. Then to 100: Page 5 of 6, the same pair. Clicking All pairs: Page 1 of 18, ring on the first pair.
- The rest line ("1,172 more pairs · matching pixels · moved with the rest") showed on Page 12 of 12 and not on Page 11.

**`tampiPaging()`** (dev only, in `evidence.ts`; run on `?screen=review&state=large`) repeats the walk above with the controls and keys a user has and reads where every step ends: 14 steps (Look-alikes opens on page 1 with Previous disabled and 50 rows; Next; PageUp; Down 49 times and across the boundary and back; PageDown to the end with the rest line shown; PageDown on the last page does nothing; Next into the last page hands focus to Previous with the list at its top and the ring in view; per page 20 and 100 keep the same pair on screen; All pairs and another list start on page 1; clicking the list you are on keeps its page). 14 of 14 pass at 1440x900 light and at 1024x700 dark in the pane. The review of Task 15 (a Sonnet reviewer, no Critical findings) found two Important cases that this walk and a mouse run now cover:
- The focus hand-off scrolled the pager into view and undid the list's reset to the top, leaving the ring off screen on an edge page. It now focuses without scrolling, and the step above asserts the list at 0px and the ring in view.
- After a mouse click on a per-page label, the focused radio would take the arrow keys. A real click on "100" followed by a real Down key now leaves 100 per page, focus on the page body, and the ring on the second row (the radio is blurred after a pointer click; a keyboard user's radio keeps its arrow keys).
- With one page (the default mock has 6 look-alikes) there is no pager and no PgUp/PgDn hint, and a PageDown is not swallowed (`defaultPrevented` false); `tampiEvidence()` passes there (segments 2, nowrap 41, sizes 33, contrast-text 99, contrast-edges 20, tooltips 4, motion 1, layout 13).
- After these fixes `tampiEvidence()` was run again at 1440x900 light and 1024x700 dark on the four page states above: the same counts and the same results as in the table.

**WebView2** (the real app, release build, Fast scan of `D:\tampi-check\ds`, 9,769 images; trusted key and mouse events through the DevTools Protocol with focus emulation on, so every tip was measured with native focus: no "dispatched" note). Scan to Review: 886 s. Review opened on Look-alikes: Look-alikes 1,180 (24 pages of 50, 12 of 100), All pairs 1,759, Page 1 of 24 with 50 rows. The same counts as the CLI's first pass. The narrowest `.ph` is 256.6px (the rule is 200px). Every run `ok: true`; `controls` does not apply. 1024x700, so the Chromium table's other size is not repeated here.

| Check | Page 1, 50 per page (50 rows), light and dark | Page 1, 100 per page (a full page), light and dark | Look-alikes last page, 100 per page (80 rows, rest line shown), light |
|---|---|---|---|
| segments | pass x2 [2] | pass x2 [2] | pass [2] |
| nowrap | pass x2 [219] | pass x2 [419] | pass [340] |
| sizes | pass x2 [123] | pass x2 [223] | pass [184] |
| contrast-text | pass x2 [499] | pass x2 [949] | pass [772] |
| contrast-edges | pass x2 [108] | pass x2 [208] | pass [170] |
| tooltips | pass x2 [4 tips] | pass x2 [4 tips] | pass [4 tips] |
| motion | pass x2 [1] | pass x2 [1] | pass [1] |
| layout | pass x2 [101] | pass x2 [201] | pass [161] |

The counts are one more than Chromium's in `sizes`, `contrast-text` and `contrast-edges`, and there are 4 tips instead of 3, because the real data has files that stay: the "stay" *i* and its count are on the top bar. Changing the page size from 50 to 100 took 41 ms to the second frame (a page of 100 rows). Opening All pairs, 1,759 rows, took 276 to 660 ms in Task 14, so a page bounds that.

Real key presses in the window (1024x700): Down 49 times reached the 50th pair of page 1 (ring in view, list scrolled 13,883px); Down once more: Page 2 of 24, ring on its first pair, list at the top; Up once: Page 1 of 24, ring on the 50th pair, scrolled 13,883px again. PageDown: Page 2; PageDown twice: Page 4; PageUp: Page 3; each time the ring was on the page's first row, in view, with the list at the top. K on that row: Move 1,758 files and "1 kept back", the ring still on the same row of page 3. S, then S and K: 1,759 files and no kept-back count, the ring still on the same row. A mouse click on Next: Page 4, Previous: Page 3. The window was never closed with edits and nothing was moved: `ds` was identical afterwards (all 9,769 paths and sizes, the same listing hash as before the scan) and `ds_duplicates` still held only its 6 `.tampi` files.

**No rule failed on the pages**, in Chromium or WebView2. The header and the pager passed where they were first placed, so nothing was added to "Changed by measurement" for them.

## Data

The measurements the design rests on (design, "Evidence", 2026-12-01).

**M1's labelled set:** 144 pairs, of which Balanced accepts 93.

| Pairs Balanced accepts | Pairs | Not duplicates |
|---|---|---|
| Hash only | 25 | 0 |
| Hash and embedding | 28 | 0 |
| Embedding only: look-alikes, Hamming above 4 | 40 | 3 |

**The owner's 100 labels** (2026-12-01): a random sample of the 1,180 look-alikes the first CLI pass moved, labelled blind to the scores. 3 were not duplicates: 3.0%, with a 95% Wilson interval of 1.0-8.5%.

**Order of the look-alike list:** how far down you must look to find all three mistakes.

| Order | Owner's 100 | M1's 40 |
|---|---|---|
| Lowest cosine first | 23 | 17 |
| Highest Hamming first | 19 | 29 |
| Random (expected) | 76 | 31 |

Measured in Task 14, in the real app on a copy of the owner's data (9,769 images, WebView2, the laptop in `docs/benchmarks.md`):

| Measurement | Rule | Result |
|---|---|---|
| Setup time estimate vs. actual scan time (fast and background) | the estimate beside real scan times, within ±30% | **Pass.** Fast: Setup said "about 14 min" (0.08 s an image, 782 s); Scan to Review took 827.5 s, 13.8 min (+6%). Background: Setup said "about 23 min" (0.14 s an image, 1,368 s); it took 1,551.9 s, 25.9 min (+13%). Both in the release build; the rates in `format.ts` stay. A repeat Fast run while other programs kept about 5 of the 8 cores busy took 1,553 s (+99%). The debug build (`npm run tauri dev`) read 2.4 images a second: 0.42 s an image, about 68 min for this dataset. |
| Scroll test on a first-pass-sized list (about 1,759 pairs): p95 frame time, longest blank image | p95 <= 33 ms, blank <= 1,000 ms | **Pass after R15** (`content-visibility` removed; pages hold at most 100 rows): p95 19.6 ms at 1280x800 and 19.3 ms at 1536x802 without it. See the table below. |
| Scan again as Done's primary action (the second pass) | a second pass finds more | **Pass.** After the keyboard run moved 1,759 files, Scan again on the 8,010 left found 147 groups · **295 to move** · 186 stay, with 204 look-alikes. The CLI's second pass also found 147 groups and moved 295. It took 609.0 s against "about 11 min" (641 s, −5%). |

Scroll test (`tampiScrollTest()` on All pairs: 1,759 pairs, 3,518 real photos, 2,000 px/s, dark; WebView2 window visible). As built, rows have `content-visibility: auto`. "Off" adds `.row{content-visibility:visible}` first; rendering every row then cost 60-77 ms once.

| Rows | Viewport | Frames | p50 | p95 | Longest blank | Other load | Result |
|---|---|---|---|---|---|---|---|
| as built | 1280x800, the real window | 23,171 | 16.6 ms | 35.4 ms | 90 ms | not measured | fail |
| as built | 1280x800, emulated | 20,571 | 16.6 ms | 35.1 ms | 89 ms | 2.4 of 8 cores busy | fail |
| as built | 1536x802, the window maximised | 28,787 | 16.6 ms | 24.8 ms | 34 ms | 2.2 of 8 | pass |
| off | 1280x800, emulated | 21,947 | 16.7 ms | 19.6 ms | 50 ms | 2.1 of 8 | pass |
| off | 1536x802, the window maximised | 28,883 | 16.7 ms | 19.3 ms | 39 ms | 2.1 of 8 | pass |

Every run scrolled to the bottom: 852,821 px at 1280x800 and 956,629 px at 1536x802, or 731,478 px under emulation. Images never stayed blank for long: the worst was 90 ms against a limit of 1,000 ms. What fails is p95 at the default size with `content-visibility: auto`. As in the Chromium pane (Task 12), that property costs more per frame than it saves here. With it off, both sizes pass with room to spare. The design gives the owner two options: the thumbnail cache from M4, or accepting it. The numbers add a third: drop `content-visibility` from `.row`. This task built none of them.

## Changed by measurement

For the owner: each change below altered the approved mockup a little because a measurement failed.

1. **Control borders use a new `--edge` token, not `--line`.** `--line` (#dedad2 light) measured 1.19:1 to 1.39:1 against the window and card backgrounds; the rule is 3:1 for component edges. `--edge` is #85827a (light, 3.28:1) and #7a7873 (dark, 4.38:1). It is used on the borders of segmented controls, selects, the folder field, secondary buttons, the info button and the confirm dialog. `--line` stays for separators and row dividers.
2. **Light accent is a little darker: #955a0b, was #9a5d0c.** The Move tag (accent on its soft background) measured 4.48:1; it is 4.72:1 now. Only the light scheme changed.
3. **The info button is a 30px target, not 20px.** The rule is that every button is at least 30px tall. The visible ring is still 20px; the button is 30px with a -5px margin, so layout does not move. The focus outline is drawn just outside the ring.
4. **"3px focus outline" is measured in device pixels.** Chromium floors outline widths to whole device pixels: 3px at device pixel ratio 1.25 renders 2.4px (3 device pixels). `focused()` passes a stop when the outline is solid and at least `floor(3 x ratio) / ratio` px wide. The CSS stays 3px.
5. **A tooltip follows its button when focus scrolls it into view, not closes.** The mockup hid every tip on any scroll, so Tab into a button inside a scrolling panel opened the tip and the browser's scroll-into-view closed it. Scrolling still closes a tip the pointer opened.
6. **Tooltip gap is bridged.** The tip sits 10px from the button and only its 12px arrow joined them, so a pointer crossing the gap left `.tipw` and closed the tip. A transparent `.tip::before` now spans the gap, above or below. No visual change.
7. **Segmented controls show the focus ring on the label only.** The clipped radio also matched the generic outline rule, so a Tab walk could pass on an invisible element. `.seg input:focus-visible` has no outline now.
8. **The Home drop zone's dashed border uses `--edge`, not `--line`.** It is a component edge (the border is what shows where to drop); `--line` measured about 1.4:1. `.drop` is now in the `contrast-edges` check.
9. **Review's rest line ("N more pairs · matching pixels · moved with the rest") has an `--edge` dashed border, not `--line`.** Its border marks the "Show them" box, so it is a component edge; `--line` measured about 1.4:1, `--edge` is 3.28:1 light and 4.38:1 dark. `.rest` is now in the `contrast-edges` check.
10. **The rest line counts only pairs that will move.** A matching-pixel pair the user kept back is no longer in "N more pairs … moved with the rest", and its thumbnails come from the same list.
11. **LargeView opens with focus on Close.** The dialog opened before its content rendered, so the browser focused the dialog box itself and drew its own ring around it; it now renders first, and Close gets the app's 3px ring.
12. **Review rows no longer use `content-visibility: auto`** (Task 14, ruling R15). The design asked for it on rows; measurement removed it. In WebView2 on the 1,759-pair list it made scrolling slower: p95 35.4 ms with it, 19.6 ms without, at 1280x800. It changes no pixels. Without it, every row renders when a list opens: All pairs took 660 ms to the next frame instead of 276 ms. No thumbnail cache was added.
13. **Segments and the Home columns use `minmax(0,1fr)`, not `1fr`** (the macOS release check). A `1fr` track cannot be narrower than its content.
    - In a segmented control, a label wider than an equal share widened its own segment. With the Mac's system font, "Background" (72.5 px of text) needs 96.5 px with its padding, more than a third of the 264 px control (84.7 px), so Mode and Speed measured 78.8 / 78.8 / 96.5 px. On Review the bold checked label made Balanced 2.6 px wider than the others. Now every segment is a third of its control. "Background" keeps 6.1 px on each side instead of 12 px, and the controls are the same width as before.
    - On Home, a recent folder with a long path widened the Recent column past the window (1,456 px in WKWebView, 1,568 px in Chromium), and the path did not end in an ellipsis. Now the two columns are always half the window each, and the path is cut with an ellipsis. With short paths the columns are the same as before.

## Fix wave (after the final review, 2026-12-06)

**The CSP, in the release build.** `npm run tauri build -- --no-bundle`, then `target/release/tampi-app.exe` with `--remote-debugging-port=9223` (WebView2 on the laptop in `docs/benchmarks.md`), driven over CDP on `D:\tampi-check\ds` (a test copy, 9,769 images). `tauri dev` never applied the CSP; this build does.

| Check | Result |
|---|---|
| CSP is in force | A fetch to `https://example.com/` was blocked by `connect-src`; an image from it was blocked by `img-src 'self' data: asset: http://asset.localhost`. Both were the only violations. |
| Console and violations, Home load (after a cache-ignoring reload) | 0 messages |
| Console and violations, Setup on `ds` | 0 CSP violations; 1 `GenericIssue` (not a CSP issue) |
| Home's recent thumbnail (`asset:`) | 1 of 1 loaded (`http://asset.localhost/...`) |
| Keep select arrow (`data:` SVG) | background image set; a `data:` image loads (`img-src` has `data:` now). Before the change a release build blocked it. |
| IPC (`invoke`) | Home listed the recent folder; Setup read the dataset: 9,769 images, "about 14 min" |
| Scan Channel | Scan started: progress read 72, 96, 120 of 9,769 ("Reading images"). Cancel returned to Setup. |

**Screens changed in the fix wave** (`tampiEvidence()` at 1024x700, Chromium, dev mock, each in light and dark; every run `ok: true`, every check that applies passed):

| State | Light | Dark |
|---|---|---|
| `?screen=setup` (Scan enabled once the default folder is checked) | ok, 9 of 9 pass | ok, 9 of 9 pass |
| `?screen=setup&state=desterr` (the default folder is refused on arrival; Scan disabled) | ok, 9 of 9 pass | ok, 9 of 9 pass |
| `?screen=done&state=moving`, after `tampiClose()` (the one-line notice shows) | ok, 6 pass, 3 n/a | ok, 6 pass, 3 n/a |
| `?screen=review` | ok, 8 pass, 1 n/a | ok, 8 pass, 1 n/a |

Close during a move: `tampiClose()` with a move running shows "Files are being moved or put back. The window can close when that finishes." and offers no Close anyway. With `?state=slowedit`, Keep both then `tampiClose()` at once: no dialog for the first 100 ms, then "Discard 1 change?" at 1,315 ms, after the edit landed.

## Home, Licenses dialog (v1 release Task 3)

WebView2 (real app, `npm run tauri dev` with the debug port open, via `scripts/webview2-cdp.mjs` `evidence()`; light and dark at 1440x900 and 1024x700). All four runs `ok: true`, on Home and with the dialog open.

| Check | Home | Licenses dialog open |
|---|---|---|
| nowrap | 4 | 5 |
| sizes | 4 | 6 |
| contrast-text | 7 | 14 |
| contrast-edges | 1 | 2 |
| motion, layout | 1, 1 | 1, 1 |

The dialog opened from the Licenses button, Esc closed it, and focus returned to the Licenses button. The debug port was closed and the app stopped afterwards.

Chromium (Vite dev page in the Claude browser pane, `?screen=home&state=licenses`, `tampiEvidence()`; light and dark at 1440x900 and 1024x700): all four runs `ok: true` with the dialog open (nowrap 6, sizes 7, contrast-text 16, contrast-edges 2, motion 1, layout 1). Opened from the Licenses button, Esc and the Close button each closed it and returned focus to the Licenses button.

## WKWebView, the real app (macOS)

**How.** The release check of v1.0.0-rc.5 (`docs/release-checks.md`, macOS), dev part. A MacBook Air (M1) on macOS 26.7.3, WebKit 21624.5.1.11.3, device pixel ratio 2. The app ran as `npm run tauri dev`, the debug build with the UI from the Vite dev server. Claude's screen control could not be granted to the bare `target/debug/tampi-app` binary. So the binary was copied into a scratch `.app` bundle with the app's identifier (`app.tampi.desktop`), signed ad hoc, and started from there. It still loaded the UI from Vite: the Web Inspector console showed "[vite] connected".

- **Data.** Copies of 360 images from a 724-image class folder (Leaf smut). Every measured scan was of a fresh copy, so none came from the cache. Review read "15 groups · 17 to move · 2 stay", Look-alikes 14, All pairs 17.
- **Runs.** `Control+Shift+E` in each state, in light and dark (System Settings → Appearance), with the window at its default size (1280x689 inside) and dragged to its smallest (1024x668 inside: 1024x700 less the 32 px title bar).
- **Files.** The file name carries no state, so Scanning, Paused and the Cancel dialog all write `scanning-*`. After each pair of presses the two new files were moved into `target/ui-evidence/<default|min>/<state>/`. That makes 52 files: 13 states, 2 schemes, 2 sizes.
- **Kit.** `?screen=kit` was set from the Web Inspector console (`location.search='?screen=kit'`), and the Inspector was closed before each press.

`[n]` is how many elements the check measured. Where two numbers are given, the first is at 1280x689 and the second at 1024x668. `n/a` is a check with nothing to measure there.

| Check | Home | Home, Licenses | Setup | Scanning | Paused | Cancel dialog |
|---|---|---|---|---|---|---|
| segments | n/a | n/a | fail x4 [2] | n/a | n/a | n/a |
| controls | n/a | n/a | pass x4 [4] | n/a | n/a | n/a |
| nowrap | pass x4 [6 / 8] | pass x4 [7 / 9] | pass x4 [16] | pass x4 [6] | pass x4 [6] | pass x4 [8] |
| sizes | pass x4 [6 / 8] | pass x4 [8 / 10] | pass x4 [22] | pass x4 [4] | pass x4 [4] | pass x4 [8] |
| contrast-text | pass x4 [11 / 15] | pass x4 [18 / 22] | pass x4 [28] | pass x4 [7] | pass x4 [7] | pass x4 [11] |
| contrast-edges | pass x4 [1] | pass x4 [2] | pass x4 [10] | pass x4 [1] | pass x4 [1] | pass x4 [2] |
| tooltips | n/a | n/a | pass x4 [5 tips] | n/a | n/a | n/a |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | fail x4 [1] | fail x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |

| Check | Review | LargeView open | Discard question | Done | Undo question | After Undo |
|---|---|---|---|---|---|---|
| segments | fail x4 [2] | fail x4 [2] | pass x4 [2] | n/a | n/a | n/a |
| controls | n/a | n/a | n/a | n/a | n/a | n/a |
| nowrap | pass x4 [69] | pass x4 [72] | pass x4 [71] | pass x4 [4] | pass x4 [6] | pass x4 [4] |
| sizes | pass x4 [45] | pass x4 [47] | pass x4 [49] | pass x4 [6] | pass x4 [10] | pass x4 [6] |
| contrast-text | pass x4 [163] | pass x4 [170] | pass x4 [168] | pass x4 [5] | pass x4 [6] | pass x4 [4] |
| contrast-edges | pass x4 [36] | pass x4 [37] | pass x4 [37] | pass x4 [1] | pass x4 [2] | pass x4 [1] |
| tooltips | pass x4 [4 tips] | n/a | n/a | n/a | n/a | n/a |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout (every `.ph` >= 200px) | pass x4 [29] | pass x4 [29] | pass x4 [29] | pass x4 [1] | pass x4 [1] | pass x4 [1] |

`ok` was true in all four runs of Scanning, Paused, the Cancel dialog, the Discard question, Done, the Undo question and After Undo. It was false in Home, Home with Licenses, Setup, Review, LargeView and Kit, for the failures listed under the screens table and the Kit table. Each failure was the same in all four runs.

The Move in each pass gave "16 files moved", 344 images left, after one Keep both; the disk agreed. Undo put the 16 back, and the folder held 360 again.

**Tab walks** (real Tab presses, System Settings → Keyboard → Keyboard navigation on, 1024x668 dark). Every stop showed a clear ring (seen, not measured), and every *i* opened its tip inside the window.
- Setup: 14 stops. The Classes *i*, Select all, None, the class checkbox, the Sensitivity *i*, the Sensitivity group (on the checked label), the Keep *i*, the Keep select, the Mode *i*, the Mode group, the Move to *i*, Change, Back, Scan. Then focus leaves the page.
- Review, the first 13 stops: Back, the stay *i*, the sensitivity *i*, the Sensitivity group, the three sidebar entries, the Look-alikes *i*, the Per page *i*, the Per page group, then Keep both and Swap down the rows. Esc closed an open tip and left focus on its *i*.

**Tooltips** (real pointer). Hovering the stay *i* opened its tip; moving the pointer from the *i* into the tip kept it open; Esc closed it with the pointer still on it. Esc also closed the Licenses dialog, the Cancel dialog, the Discard question and LargeView.

**Review keys.** Down and Up moved the ring one pair at a time, and the ringed row stayed in view. K: 16 to move and "1 kept back"; K again: 17. S: "1 more in this group now moves", 18 to move · 1 stay; S again: 17 · 2 stay. Space: LargeView for the ringed pair, focus on Close with a ring. Esc closed it.

**Dialogs opened by a click show the ring.** In WKWebView the safe button of a dialog opened by a pointer (Keep scanning, Keep editing, Cancel on the Undo question) shows its focus ring at once. WebView2 shows it only after the first key (see Task 14).

**Reduce motion.** On macOS 26 the switch is under System Settings → Accessibility → Motion, not Display. With it on, `matchMedia('(prefers-reduced-motion: reduce)')` matched, and the Web Inspector showed the reduced-motion rule applied to every element. A sampler in the console ran every 250 ms through Home, Setup, a scan of a fresh 120-image copy, Review and LargeView. It counted the elements with a non-zero transition duration or an animation, and `document.getAnimations()`. Over 215 samples both were 0 every time.

**The four manual checks** (dev build). The folder picker opened Setup. Dragging a folder from Finder onto Home highlighted the drop zone, and the drop opened Setup. Open folder on Done opened Finder at the duplicates folder. On Review, K and then the window's close button asked "Discard 1 change?". Keep editing kept the edit (3 to move, 1 kept back). Closing again and choosing Discard closed the app, and its process exited.

The scroll test (dev step 7) was not run.

**After the fix** ("Changed by measurement", item 13). The same setup on the same Mac, the same day, with the CSS change loaded from Vite. Only the states that hold a segmented control or the Home columns were measured again: 7 states, light and dark, at 1280x689 and 1024x668, so 28 runs. Every run had `ok: true`.
- **Data.** The Recent list held 7 folders at 1280x689 and 8 at 1024x668 (the new test copy was added in between). Six were missing test copies, and one had the long path that overflowed before. Review used a different 360-image copy of the same class folder: "23 groups · 45 to move · 5 stay", Look-alikes 37, All pairs 45. So the counts differ from the first run.
- **Files.** `target/ui-evidence/fix-default/<state>/` and `fix-min/<state>/`.

| Check | Home | Home, Licenses | Setup | Review | LargeView open | Discard question | Kit |
|---|---|---|---|---|---|---|---|
| segments | n/a | n/a | pass x4 [2] | pass x4 [2] | pass x4 [2] | pass x4 [2] | pass x4 [2] |
| controls | n/a | n/a | pass x4 [4] | n/a | n/a | n/a | pass x4 [4] |
| nowrap | pass x4 [22 / 23] | pass x4 [23 / 24] | pass x4 [16] | pass x4 [161] | pass x4 [164] | pass x4 [163] | pass x4 [27] |
| sizes | pass x4 [16 / 17] | pass x4 [18 / 19] | pass x4 [22] | pass x4 [91] | pass x4 [93] | pass x4 [95] | pass x4 [26] |
| contrast-text | pass x4 [13 / 15] | pass x4 [20 / 22] | pass x4 [28] | pass x4 [370] | pass x4 [377] | pass x4 [375] | pass x4 [43] |
| contrast-edges | pass x4 [1] | pass x4 [2] | pass x4 [10] | pass x4 [82] | pass x4 [83] | pass x4 [83] | pass x4 [17] |
| tooltips | n/a | n/a | pass x4 [5 tips] | pass x4 [4 tips] | n/a | n/a | pass x4 [12 tips] |
| motion | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [1] |
| layout | pass x4 [1] | pass x4 [1] | pass x4 [1] | pass x4 [75] | pass x4 [75] | pass x4 [75] | pass x4 [1] |

Chromium after the fix (the browser pane on the same Mac, Vite dev mock): Kit, Setup, Review, Home and Home with Licenses all had `ok: true` at 1024x700 dark and at 1440x900 light. Home was run with a long path written into its first recent. Every segment of Setup and Kit measured 84.7 px; Review's Sensitivity measured 80.7 px each, and its control stayed 252 px wide. With the old rules put back in the same page, Setup measured 78.8 / 78.8 / 96.5 px, Review 79.8 / 82.4 / 79.8 px, and Home 1,568 px wide: the same failures as in WKWebView.
