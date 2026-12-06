<script lang="ts">
  import { openDataset, openPath, undo, type ApplyResult, type Dataset, type Skip } from '../lib/api'
  import { undoAsk } from '../lib/done'
  import { count, fileName, files, shortPath } from '../lib/format'
  import Confirm from '../components/Confirm.svelte'

  // result is null after a failed move: `error` is then the one line to show, and Undo is the way back.
  let { dataset, result, dest, error = '', moving = $bindable(false), onrescan }: { dataset: Dataset; result: ApplyResult | null; dest: string; error?: string; moving?: boolean; onrescan: (d: Dataset) => void } = $props()

  let confirm: ReturnType<typeof Confirm>
  let busy = $state(false) // one Undo (or Scan again) at a time: a second click cannot ask or run again
  let restored = $state<{ n: number; skipped: Skip[] } | null>(null)
  let problem = $state('')

  const failed = $derived(result === null)
  const showScan = $derived(!failed || restored !== null)
  const skipped = $derived(restored ? restored.skipped : (result?.skipped ?? []))
  const line = $derived(restored ? `from ${shortPath(dest)}` : result ? `to ${shortPath(dest)} · ${count(result.images_left)} images left` : '')
  const shown = $derived(problem || (failed && !restored ? error : ''))

  async function run(job: () => Promise<void>) {
    if (busy) return
    busy = true
    problem = ''
    try {
      await job()
    } catch (e) {
      problem = String(e).split('\n')[0]
    } finally {
      busy = false
    }
  }

  const doUndo = () =>
    run(async () => {
      if (!(await confirm.ask(undoAsk(result ? result.moved : null)))) return
      moving = true // the window must not close while files are put back
      try {
        const r = await undo(dest)
        restored = { n: r.restored, skipped: r.skipped }
      } finally {
        moving = false
      }
    })
  const scanAgain = () => run(async () => onrescan(await openDataset(dataset.root)))
  const openFolder = () => run(() => openPath(dest))
</script>

<div class="done">
  <div class="big num">{restored ? `${files(restored.n)} restored` : result ? `${files(result.moved)} moved` : 'Moving stopped'}</div>
  {#if line}<p class="dline" title={dest}>{line}</p>{/if}
  {#if shown}<p class="err" role="alert">{shown}</p>{/if}
  {#if result?.warning && !restored}<p class="dline">{result.warning}</p>{/if}
  {#if skipped.length}
    <h2 class="h3">{count(skipped.length)} not {restored ? 'restored' : 'moved'}</h2>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex: a scrolling region must be reachable by keyboard to be scrolled -->
    <div class="skips" role="region" tabindex="0" aria-label={`Files not ${restored ? 'restored' : 'moved'}`}>
      <ul>{#each skipped as s (s.path)}<li><span class="fn" title={s.path}>{fileName(s.path)}</span><span class="why">{s.reason}</span></li>{/each}</ul>
    </div>
  {/if}
  <div class="row2">
    {#if showScan}
      <button type="button" class="btn primary" disabled={busy} onclick={scanAgain}>Scan again</button>
      <button type="button" class="btn secondary" disabled={busy} onclick={openFolder}>Open folder</button>
      <button type="button" class="btn ghost" disabled={busy || restored !== null} onclick={doUndo}>Undo</button>
    {:else}
      <button type="button" class="btn primary" disabled={busy} onclick={doUndo}>Undo</button>
      <button type="button" class="btn secondary" disabled={busy} onclick={openFolder}>Open folder</button>
    {/if}
  </div>
</div>
<Confirm bind:this={confirm} />
