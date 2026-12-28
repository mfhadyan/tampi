<script lang="ts">
  import { tick } from 'svelte'
  import { apply, imageUrl, review, setStays, swap, type ApplyResult, type Dataset, type ReviewData, type Row, type Sensitivity, type Settings } from '../lib/api'
  import { className, count, files } from '../lib/format'
  import { dropFocus, keyAct } from '../lib/keys'
  import { changeCount, counts, defaultView, leave, list, PAGE_SIZE, PAGE_SIZES, pageCount, pageFirst, pageOf, pageRows, pairKey, replaceGroup, replaceRow, restRows, step, swapNote, type View } from '../lib/review'
  import { baseName } from '../lib/setup'
  import Confirm from '../components/Confirm.svelte'
  import Info from '../components/Info.svelte'
  import LargeView from '../components/LargeView.svelte'
  import PairRow from '../components/PairRow.svelte'
  import Segmented from '../components/Segmented.svelte'
  import Unreadable from '../components/Unreadable.svelte'

  let { dataset, data, settings = $bindable(), changes = $bindable(0), moving = $bindable(false), onback, onmoved, onfailed }: {
    dataset: Dataset; data: ReviewData; settings: Settings; changes?: number; moving?: boolean
    onback: () => void; onmoved: (r: ApplyResult) => void; onfailed: (error: string) => void
  } = $props()

  // Rows are only ever replaced, never mutated, so they need no deep proxy (1,759 rows on a first pass).
  let rows = $state.raw<Row[]>([])
  let original = $state.raw<Row[]>([])
  let tHash = $state(0)
  let groups = $state(0)
  let view = $state<View>({ kind: 'all' })
  let cursor = $state<string | null>(null)
  let notes = $state<Record<string, string>>({})
  let seen = $state.raw(new Set<string>()) // pairKeys of the reviewed pairs, while Review is open
  let sens = $state(settings.sensitivity)
  let size = $state<number>(PAGE_SIZE)
  let busy = $state<'' | 'regroup' | 'move'>('')
  let error = $state('')
  let editing: Promise<unknown> | null = null // the Keep both or Swap in flight
  let queue: HTMLDivElement
  let confirm: ReturnType<typeof Confirm>
  let large: ReturnType<typeof LargeView>

  const c = $derived(counts(rows, tHash))
  const shown = $derived(list(rows, view, tHash))
  const rest = $derived(view.kind === 'lookalikes' ? restRows(rows, tHash) : [])
  const current = $derived(shown.find((r) => pairKey(r) === cursor) ?? null)
  // The page is the one holding the ring, so the ring is never off screen, a re-sort or a page-size change follows the pair, and a new list starts on page 1.
  const pages = $derived(pageCount(shown.length, size))
  const page = $derived(pageOf(shown, cursor, size))
  const visible = $derived(pageRows(shown, page, size))
  const n = $derived(changeCount(original, rows))
  const reviewed = $derived(shown.filter((r) => seen.has(pairKey(r))).length)
  $effect(() => {
    changes = n
  })
  $effect(() => {
    moving = busy === 'move'
  })

  /** For the close prompt: resolves when no Keep both or Swap is in flight, with the counts up to date. */
  export async function settled() {
    while (editing) await editing
    await tick()
  }
  /** For the close prompt: whether an edit is in flight right now. */
  export function isEditing() {
    return editing !== null
  }

  const oneLine = (e: unknown) => String(e).split('\n')[0]
  const title = (v: View) => (v.kind === 'lookalikes' ? 'Check these first' : v.kind === 'all' ? 'All pairs' : className(v.name))
  const same = (a: View, b: View) => a.kind === b.kind && (a.kind !== 'class' || a.name === (b as typeof a).name)

  function load(d: ReviewData) {
    ;[rows, original, tHash, groups, notes, seen] = [d.rows, d.rows, d.t_hash, d.groups, {}, new Set()] // a regroup makes new groups, so the old marks mean nothing
    show(defaultView(d.rows, d.t_hash))
  }
  // svelte-ignore state_referenced_locally
  load(data) // Scanning's result; a regroup replaces it here, not in App

  // Scrolls the ring row into view after ↑/↓ or a Swap that moves it. Not on a click: the row would move under the pointer and lose the click.
  async function reveal() {
    await tick()
    queue.querySelector('.row.cur')?.scrollIntoView({ block: 'nearest' })
  }

  // Moving down marks the pair the ring leaves; moving up does not. Opening another list moves the ring without marking (show).
  function moveTo(key: string | null) {
    seen = leave(seen, shown, cursor, key)
    cursor = key
  }
  // Keep both, Swap and Space mark the pair they act on.
  const mark = (r: Row) => (seen = leave(seen, shown, pairKey(r), null))

  // Clicking the list you are on is not a change: it keeps your page.
  const go = (v: View) => same(v, view) || show(v)

  function show(v: View) {
    view = v
    cursor = step(list(rows, v, tHash), null, 1)
    if (queue) queue.scrollTop = 0
  }

  // Page turns put the ring on the page's first pair and the list back at its top.
  function goPage(p: number): boolean {
    if (p < 1 || p > pages) return false
    moveTo(pageFirst(shown, p, size))
    if (queue) queue.scrollTop = 0
    return true
  }

  // A turned button may now be disabled, and a disabled button drops keyboard focus: hand it to the other one.
  async function turn(d: 1 | -1, btn: HTMLButtonElement) {
    goPage(page + d)
    await tick()
    if (btn.disabled) btn.parentElement?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus({ preventScroll: true }) // the list stays at its top, with the ring in view
  }

  // One Keep both or Swap at a time. Not shown: it takes a few ms.
  function edit(f: () => Promise<void>) {
    if (editing) return
    editing = f()
      .then(() => (error = ''), (e) => (error = oneLine(e)))
      .finally(() => (editing = null))
  }

  const keep = (r: Row) =>
    edit(async () => {
      mark(r)
      rows = replaceRow(rows, await setStays(r.rel_path, !r.kept_back))
    })

  const swapPair = (r: Row) =>
    edit(async () => {
      mark(r)
      const after = replaceGroup(rows, r.group_id, await swap(r.group_id, r.rel_path))
      const note = swapNote(rows, after, r.group_id)
      const { [pairKey(r)]: _, ...others } = notes
      notes = note ? { ...others, [pairKey(r)]: note } : others
      rows = after // the pair keeps its pairKey, so the cursor stays on it
      reveal()
    })

  // An edit still in flight lands first, so it is counted (and asked about), never dropped silently.
  async function discard() {
    while (editing) await editing
    return n === 0 || confirm.ask({ title: `Discard ${count(n)} ${n === 1 ? 'change' : 'changes'}?`, body: 'The choices you made on these pairs will be lost.', confirm: 'Discard', cancel: 'Keep editing' })
  }

  async function pick(v: Sensitivity) {
    if (v === sens) return
    const was = sens
    // Keyboard focus ends on the checked radio: a "no" leaves it on the refused one, and disabling the group drops it.
    const seg = document.activeElement?.closest('fieldset')
    sens = v
    if (await discard()) {
      busy = 'regroup'
      try {
        load(await review(v, settings.keep, settings.dest))
        settings.sensitivity = v
        error = ''
      } catch (e) {
        sens = was
        error = oneLine(e)
      } finally {
        busy = ''
      }
    } else sens = was // the radio goes back
    if (seg) {
      await tick()
      seg.querySelector<HTMLInputElement>('input:checked')?.focus()
    }
  }

  async function back() {
    if (await discard()) onback()
  }

  async function move() {
    busy = 'move'
    while (editing) await editing // the plan Rust applies includes the last edit
    try {
      onmoved(await apply())
    } catch (e) {
      onfailed(oneLine(e))
    }
  }

  // Whether focus came from a pointer: a clicked button shows no ring until a key is pressed.
  // (:focus-visible cannot tell: Chromium starts matching it on the keydown itself.)
  let pointer = false

  function onkey(e: KeyboardEvent) {
    const el = e.target as HTMLElement
    const t = { tag: el.tagName ?? '', ring: !pointer }
    pointer = false
    const act = keyAct(e, t, document.querySelector('dialog[open]') !== null)
    if (!act || busy) return
    const turns = act === 'pagenext' ? page < pages : act === 'pageprev' ? page > 1 : true
    if (!turns) return // nothing to turn to: the browser keeps its own PageUp / PageDown
    e.preventDefault()
    if (dropFocus(act, t)) el.blur()
    if (act === 'prev' || act === 'next') {
      const was = page
      moveTo(step(shown, cursor, act === 'next' ? 1 : -1))
      if (page > was && queue) queue.scrollTop = 0 // a new page opens at its top, above its first row
      reveal()
    } else if (act === 'pageprev' || act === 'pagenext') goPage(page + (act === 'pagenext' ? 1 : -1))
    else if (!current) return
    else if (act === 'keep') keep(current)
    else if (act === 'swap') swapPair(current)
    else {
      mark(current)
      large.show(current)
    }
  }
</script>

<svelte:window onkeydown={onkey} onpointerdown={() => (pointer = true)} />

<div class="rtop">
  <button type="button" class="btn ghost sm" disabled={busy !== ''} onclick={back}>Back</button>
  <span class="t" title={dataset.root}>{dataset.name}</span>
  <span class="c num">{count(groups)} groups · {count(c.moves)} to move{c.stays > 0 ? ` · ${count(c.stays)} unsure` : ''}</span>
  <Info label="About these numbers" text={`A group is a set of photos that look like duplicates. One stays and the others move.${c.stays > 0 ? ' Unsure photos stay too: they only match the kept photo through another photo. Scan again after moving finds the real duplicates among them.' : ''}`} />
  {#if data.unreadable.length}<Unreadable items={data.unreadable} />{/if}
  <span class="grow"></span>
  <Info label="About sensitivity" text="Changing this regroups at once, without scanning again." />
  <Segmented legend="Sensitivity" name="review-sensitivity" bind:value={() => sens, pick} width="252px" disabled={busy !== ''} options={[{ value: 'strict', label: 'Strict' }, { value: 'balanced', label: 'Balanced' }, { value: 'loose', label: 'Loose' }]} />
</div>
<div class="qa">
  <nav class="side" aria-label="Pairs">
    <button type="button" disabled={busy !== ''} aria-current={view.kind === 'lookalikes' ? 'page' : undefined} onclick={() => go({ kind: 'lookalikes' })}><span class="nm">Check these first</span><span class="n">{count(c.lookalikes)}</span></button>
    <button type="button" disabled={busy !== ''} aria-current={view.kind === 'all' ? 'page' : undefined} onclick={() => go({ kind: 'all' })}><span class="nm">All pairs</span><span class="n">{count(c.all)}</span></button>
    {#if c.classes.length}<p class="h3">Classes</p>{/if}
    {#each c.classes as [name, k] (name)}
      {@const v = { kind: 'class' as const, name }}
      <button type="button" disabled={busy !== ''} aria-current={same(view, v) ? 'page' : undefined} onclick={() => go(v)}><span class="nm">{className(name)}</span><span class="n">{count(k)}</span></button>
    {/each}
  </nav>
  <div class="queue" bind:this={queue}>
    {#if c.all === 0}
      <p class="empty">No duplicates found.{sens === 'loose' ? '' : ' Loose, at the top right, finds more.'}</p>
      <button type="button" class="btn secondary" disabled={busy !== ''} onclick={onback}>Back to settings</button>
    {:else}
      <div class="qhead">
        <h3>{title(view)}</h3>
        {#if view.kind === 'lookalikes'}<Info label="About the pairs to check first" text="These look alike, but their pixels differ. Mistakes are most likely here: in the author's test, every wrong pair was in this list. The least similar come first, so check from the top until mistakes stop showing up." />{/if}
        <span class="seen-n num">{count(reviewed)} of {count(shown.length)} reviewed</span>
        <span class="grow"></span>
        <span class="lbl" aria-hidden="true">Per page</span>
        <Info label="About pairs per page" text="How many pairs one page lists. Move still applies to every pair in the plan, not only this page." />
        <Segmented legend="Per page" name="review-page-size" bind:value={() => String(size), (v) => { size = Number(v); if (pointer) (document.activeElement as HTMLElement | null)?.blur(); reveal() }} width="156px" disabled={busy !== ''} options={PAGE_SIZES.map((k) => ({ value: String(k), label: String(k) }))} />
      </div>
      {#each visible as r (pairKey(r))}
        {@const key = pairKey(r)}
        <PairRow row={r} cur={key === cursor} low={r.hamming > tHash} note={notes[key] ?? null} seen={seen.has(key)} disabled={busy !== ''} onselect={() => moveTo(key)} onkeep={() => keep(r)} onswap={() => swapPair(r)} />
      {/each}
      {#if rest.length > 0 && page === pages}
        <div class="rest">
          <span class="thumbs">{#each rest.slice(0, 5) as r (pairKey(r))}<img src={imageUrl(r.src)} alt="" loading="lazy" decoding="async" />{/each}</span>
          <span><b>{count(rest.length)} more {rest.length === 1 ? 'pair' : 'pairs'}</b> · almost identical · these move too</span>
          <span class="grow"></span>
          <button type="button" class="btn secondary sm" disabled={busy !== ''} onclick={() => show({ kind: 'all' })}>Show them</button>
        </div>
      {/if}
      {#if pages > 1}
        <nav class="pager" aria-label="Pages">
          <button type="button" class="btn secondary sm" disabled={busy !== '' || page === 1} onclick={(e) => turn(-1, e.currentTarget)}>Previous</button>
          <span class="num" aria-live="polite">Page {page} of {pages}</span>
          <button type="button" class="btn secondary sm" disabled={busy !== '' || page === pages} onclick={(e) => turn(1, e.currentTarget)}>Next</button>
        </nav>
      {/if}
    {/if}
  </div>
</div>
<div class="foot">
  <span class="hint"><span><span class="kbd">↑</span> <span class="kbd">↓</span> pair</span>{#if pages > 1}<span><span class="kbd">PgUp</span> <span class="kbd">PgDn</span> page</span>{/if}<span><span class="kbd">K</span> keep both</span><span><span class="kbd">S</span> keep the other</span><span><span class="kbd">Space</span> view large</span></span>
  <span class="grow err" role="alert">{error}</span>
  {#if c.keptBack > 0}<span class="hint num">{count(c.keptBack)} kept back</span>{/if}
  {#if c.moves > 0}<span class="dest" title={settings.dest}><span>To {baseName(settings.dest)}</span><span>You can undo this</span></span>{/if}
  <button type="button" class="btn primary" disabled={c.moves === 0 || busy !== ''} onclick={move}>{busy === 'move' ? 'Moving…' : `Move ${files(c.moves)}`}</button>
</div>
<Confirm bind:this={confirm} />
<LargeView bind:this={large} />
