# UI evidence

Every UI rule in `docs/superpowers/specs/2026-11-30-desktop-ui-design.md` is proven by a measurement, not by looking. The checks live in `ui/src/lib/evidence.ts` (dev only, never in a production build). `tampiEvidence()` measures the current screen; `tampiEvidence.focused()` reads the focus outline after a real Tab press; `tampiScrollTest()` scrolls Review's list.

How to run (Tasks 9, 10, 12 and 13 repeat it on their screens):

1. `npm run dev -w ui`, open `http://localhost:5173/?screen=<name>` in the browser pane (the dev mock answers every command).
2. At 1440x900 and 1024x700, light and dark, run `await tampiEvidence()`. Every check must pass.
3. Press real Tab keys through the screen and read `tampiEvidence.focused()` at each stop.
4. Record the numbers here in the Chromium column. WebView2 and WKWebView are filled in Task 14, in the real app (`Ctrl+Shift+E` writes `target/ui-evidence/<screen>-<scheme>-<w>x<h>-<engine>.json` in a debug build).
5. A failing check is fixed. If the fix changes the approved look, it is listed under "Changed by measurement".

Numbers only. No screenshots of real photos are committed.

## Kit (shared controls, Task 8)

`?screen=kit`: Info at the top edge, at the right edge, at the bottom edge and inside a scrolling panel; two Segmented controls; a select; a folder field; buttons, tags and a Confirm dialog.

Chromium: the browser pane (Chrome 156, device pixel ratio 1.25). Each cell is the result in the four runs: 1440x900 light, 1440x900 dark, 1024x700 light, 1024x700 dark. The number in brackets is how many elements the check measured (the same in all four runs unless two are given). A check that measures nothing does not pass; one with no subject on a screen (no tips, no segmented control, no `.field`) reports `applies: false` and does not pass either. The run is good when `ok` is true: every check passed or does not apply.

| Check | Chromium (pane) | WebView2 | WKWebView |
|---|---|---|---|
| segments (equal segment widths, within 1px) | pass x4 [2 fieldsets] | Task 14 | Task 14 |
| controls (four `.field` controls: same left edge, 264 +/- 1px) | pass x4 [4 fields] | Task 14 | Task 14 |
| nowrap (labels, buttons, tags, headings on one line) | pass x4 [26 elements] | Task 14 | Task 14 |
| sizes (targets >= 30px, buttons and selects >= 36px) | pass x4 (buttons 36px, info 30px, segments 30px) [25 elements] | Task 14 | Task 14 |
| contrast-text (>= 4.5:1, 3:1 large) | pass x4 (lowest 4.72 light, 6.68 dark) [42-43 text elements, colours read through alpha, oklab, lab and display-p3] | Task 14 | Task 14 |
| contrast-edges (control borders >= 3:1) | pass x4 (3.28 light, 4.38 dark) [17 elements] | Task 14 | Task 14 |
| tooltips (hover, focus, Esc, in view, not covered, hoverable; 12 tips) | pass x4 [12 tips; also 9 gap points each] | Task 14 | Task 14 |
| motion (reduced-motion rule) | pass x4 [1 rule] | Task 14 | Task 14 |
| layout (no horizontal scroll) | pass x4 [1 page] | Task 14 | Task 14 |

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
| Home | all nine | Task 9 (below) | Task 14 | Task 14 |
| Setup | all nine | Task 9 (below) | Task 14 | Task 14 |
| Scanning | all nine | Task 12 | Task 14 | Task 14 |
| Review | all nine, `.ph` >= 200px | Task 12 | Task 14 | Task 14 |
| Done | all nine | Task 13 | Task 14 | Task 14 |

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

To fill in Task 14, on the real app and the owner's data:

| Measurement | Rule | Result |
|---|---|---|
| Setup time estimate vs. actual scan time (fast and background) | the estimate beside real scan times | Task 14 |
| Scroll test on a first-pass-sized list (about 1,759 pairs): p95 frame time, longest blank image | p95 <= 33 ms, blank <= 1,000 ms | Task 14 |
| Scan again as Done's primary action (the second pass) | a second pass finds more | Task 14 |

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
