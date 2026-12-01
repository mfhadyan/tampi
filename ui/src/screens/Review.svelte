<script lang="ts">
  import { tick } from 'svelte'
  import { apply, imageUrl, review, setStays, swap, type ApplyResult, type Dataset, type ReviewData, type Row, type Sensitivity, type Settings } from '../lib/api'
  import { count, files } from '../lib/format'
  import { dropFocus, keyAct } from '../lib/keys'
  import { changeCount, counts, defaultView, list, pairKey, replaceGroup, replaceRow, restRows, step, swapNote, type View } from '../lib/review'
  import Confirm from '../components/Confirm.svelte'
  import Info from '../components/Info.svelte'
  import LargeView from '../components/LargeView.svelte'
  import PairRow from '../components/PairRow.svelte'
  import Segmented from '../components/Segmented.svelte'

  let { dataset, data, settings = $bindable(), changes = $bindable(0), onback, onmoved, onfailed }: {
    dataset: Dataset; data: ReviewData; settings: Settings; changes?: number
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
  let sens = $state(settings.sensitivity)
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
  const n = $derived(changeCount(original, rows))
  $effect(() => {
    changes = n
  })

  const oneLine = (e: unknown) => String(e).split('\n')[0]
  const title = (v: View) => (v.kind === 'lookalikes' ? 'Look-alikes' : v.kind === 'all' ? 'All pairs' : v.name)
  const same = (a: View, b: View) => a.kind === b.kind && (a.kind !== 'class' || a.name === (b as typeof a).name)

  function load(d: ReviewData) {
    ;[rows, original, tHash, groups, notes] = [d.rows, d.rows, d.t_hash, d.groups, {}]
    show(defaultView(d.rows, d.t_hash))
  }
  // svelte-ignore state_referenced_locally
  load(data) // Scanning's result; a regroup replaces it here, not in App

  // Scrolls the ring row into view after ↑/↓ or a Swap that moves it. Not on a click: the row would move under the pointer and lose the click.
  async function reveal() {
    await tick()
    queue.querySelector('.row.cur')?.scrollIntoView({ block: 'nearest' })
  }

  function show(v: View) {
    view = v
    cursor = step(list(rows, v, tHash), null, 1)
    if (queue) queue.scrollTop = 0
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
      rows = replaceRow(rows, await setStays(r.rel_path, !r.kept_back))
    })

  const swapPair = (r: Row) =>
    edit(async () => {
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
    return n === 0 || confirm.ask({ title: `Discard ${count(n)} ${n === 1 ? 'change' : 'changes'}?`, body: 'Your Keep both and Swap edits will be lost.', confirm: 'Discard', cancel: 'Keep editing' })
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
    e.preventDefault()
    if (dropFocus(act, t)) el.blur()
    if (act === 'prev' || act === 'next') {
      cursor = step(shown, cursor, act === 'next' ? 1 : -1)
      reveal()
    } else if (!current) return
    else if (act === 'keep') keep(current)
    else if (act === 'swap') swapPair(current)
    else large.show(current)
  }
</script>

<svelte:window onkeydown={onkey} onpointerdown={() => (pointer = true)} />

<div class="rtop">
  <button type="button" class="btn ghost sm" disabled={busy !== ''} onclick={back}>Back</button>
  <span class="t">{dataset.name}</span>
  <span class="c num">{count(groups)} groups · {count(c.moves)} to move{c.stays > 0 ? ` · ${count(c.stays)} stay` : ''}</span>
  {#if c.stays > 0}<Info label="About files that stay" text="These only match the kept photo through another photo, so they stay. Scan again after moving finds the real duplicates among them." />{/if}
  <span class="grow"></span>
  <Info label="About sensitivity" text="Changing this regroups at once, without scanning again." />
  <Segmented legend="Sensitivity" name="review-sensitivity" bind:value={() => sens, pick} width="252px" disabled={busy !== ''} options={[{ value: 'strict', label: 'Strict' }, { value: 'balanced', label: 'Balanced' }, { value: 'loose', label: 'Loose' }]} />
</div>
<div class="qa">
  <nav class="side" aria-label="Pairs">
    <button type="button" disabled={busy !== ''} aria-current={view.kind === 'lookalikes' ? 'page' : undefined} onclick={() => show({ kind: 'lookalikes' })}><span class="nm">Look-alikes</span><span class="n">{count(c.lookalikes)}</span></button>
    <button type="button" disabled={busy !== ''} aria-current={view.kind === 'all' ? 'page' : undefined} onclick={() => show({ kind: 'all' })}><span class="nm">All pairs</span><span class="n">{count(c.all)}</span></button>
    {#if c.classes.length}<p class="h3">Classes</p>{/if}
    {#each c.classes as [name, k] (name)}
      {@const v = { kind: 'class' as const, name }}
      <button type="button" disabled={busy !== ''} aria-current={same(view, v) ? 'page' : undefined} onclick={() => show(v)}><span class="nm">{name}</span><span class="n">{count(k)}</span></button>
    {/each}
  </nav>
  <div class="queue" bind:this={queue}>
    {#if c.all === 0}
      <p class="empty">No duplicates found.</p>
      <button type="button" class="btn secondary" disabled={busy !== ''} onclick={onback}>New scan</button>
    {:else}
      <div class="qhead">
        <h3>{title(view)}</h3>
        {#if view.kind === 'lookalikes'}<Info label="About look-alikes" text="These look alike, but their pixels differ. Every mistake in your labelled pairs was in this list, so check from the top until mistakes stop showing up." />{/if}
      </div>
      {#each shown as r (pairKey(r))}
        {@const key = pairKey(r)}
        <PairRow row={r} cur={key === cursor} low={r.hamming > tHash} note={notes[key] ?? null} disabled={busy !== ''} onselect={() => (cursor = key)} onkeep={() => keep(r)} onswap={() => swapPair(r)} />
      {/each}
      {#if rest.length > 0}
        <div class="rest">
          <span class="thumbs">{#each rest.slice(0, 5) as r (pairKey(r))}<img src={imageUrl(r.src)} alt="" loading="lazy" decoding="async" />{/each}</span>
          <span><b>{count(rest.length)} more {rest.length === 1 ? 'pair' : 'pairs'}</b> · matching pixels · moved with the rest</span>
          <span class="grow"></span>
          <button type="button" class="btn secondary sm" disabled={busy !== ''} onclick={() => show({ kind: 'all' })}>Show them</button>
        </div>
      {/if}
    {/if}
  </div>
</div>
<div class="foot">
  <span class="hint"><span><span class="kbd">↑</span> <span class="kbd">↓</span> pair</span><span><span class="kbd">K</span> keep both</span><span><span class="kbd">S</span> swap</span><span><span class="kbd">Space</span> view large</span></span>
  <span class="grow err" role="alert">{error}</span>
  {#if c.keptBack > 0}<span class="hint num">{count(c.keptBack)} kept back</span>{/if}
  <button type="button" class="btn primary" disabled={c.moves === 0 || busy !== ''} onclick={move}>{busy === 'move' ? 'Moving…' : `Move ${files(c.moves)}`}</button>
</div>
<Confirm bind:this={confirm} />
<LargeView bind:this={large} />
