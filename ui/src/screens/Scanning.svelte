<script lang="ts">
  import { onMount } from 'svelte'
  import { cancelScan, imageUrl, pauseScan, resumeScan, review, startScan, type Dataset, type Phase, type ReviewData, type Settings } from '../lib/api'
  import { count, timeLeft } from '../lib/format'
  import { activeMs, afterScan, needsConfirm, phaseLabel, pushLast } from '../lib/scan'
  import { selectedImages } from '../lib/setup'
  import Confirm from '../components/Confirm.svelte'

  let { dataset, settings, oncancel, ondone, onerror }: { dataset: Dataset; settings: Settings; oncancel: () => void; ondone: (d: ReviewData) => void; onerror: (message: string) => void } = $props()

  let done = $state(0)
  let total = $state(0)
  const shown = $derived(total || selectedImages(dataset.classes, settings.classes)) // until the first progress event
  let phase = $state<Phase>('scan')
  let comparing = $state(false)
  let paused = $state(false)
  let left = $state<string | null>(null)
  let strip = $state<string[]>([])
  let confirm: ReturnType<typeof Confirm>

  const startedAt = Date.now()
  let pausedMs = 0
  let pausedAt: number | null = null
  let cancelled = false
  let gone = false
  const active = () => activeMs(startedAt, Date.now(), pausedMs, pausedAt)

  onMount(() => {
    run()
    return () => (gone = true)
  })

  const oneLine = (e: unknown) => String(e).split('\n')[0]

  async function run() {
    try {
      await startScan({ root: dataset.root, classes: settings.classes, mode: settings.mode }, (p) => {
        // A cancel sent before the scan had started is reset by that start. Progress after a cancel means it was lost.
        if (cancelled) cancelScan().catch(() => {})
        done = p.done
        total = p.total
        phase = p.phase
        strip = pushLast(strip, p.last)
        left = p.phase === 'encode' ? timeLeft(active(), p.done, p.total) : null
      })
      const first = afterScan(cancelled, gone)
      if (first !== 'review') return first === 'cancel' ? oncancel() : undefined
      comparing = true
      const data = await review(settings.sensitivity, settings.keep, settings.dest)
      const next = afterScan(cancelled, gone) // Stop may have been confirmed while this ran
      if (next === 'review') ondone(data)
      else if (next === 'cancel') oncancel()
    } catch (e) {
      if (gone) return
      if (cancelled || String(e) === 'cancelled') oncancel()
      else onerror(oneLine(e))
    }
  }

  // A failed pause, resume or cancel is not shown as done: the scan is stopped best-effort and Setup shows the error.
  function failed(e: unknown) {
    cancelScan().catch(() => {})
    if (!gone) onerror(oneLine(e))
  }

  async function togglePause() {
    const now = Date.now()
    try {
      if (paused) {
        await resumeScan()
        pausedMs += now - pausedAt!
        pausedAt = null
        paused = false
      } else {
        await pauseScan()
        pausedAt = now
        paused = true
      }
    } catch (e) {
      failed(e)
    }
  }

  async function cancel() {
    if (needsConfirm(active()) && !(await confirm.ask({ title: 'Stop scanning?', body: 'Your photos are not changed. There will be no results to review.', confirm: 'Stop', cancel: 'Keep scanning' }))) return
    try {
      await cancelScan()
      cancelled = true
    } catch (e) {
      failed(e)
    }
  }
</script>

<div class="scan">
  <div class="big num">{count(done)} <small>/ {count(shown)}</small></div>
  <div class="prog" role="progressbar" aria-valuemin="0" aria-valuemax={shown} aria-valuenow={done} aria-label="Scan progress"><i style:transform="scaleX({shown ? done / shown : 0})"></i></div>
  <div class="meta num">
    <span>{phaseLabel(phase, comparing)}</span>
    {#if paused}<span>Paused</span>{:else if !comparing}<span>{left ?? 'Estimating…'}</span>{/if}
    <span>{{ fast: 'Fast', light: 'Light', background: 'Background' }[settings.mode]}</span>
  </div>
  <div class="strip">{#each strip as p (p)}<img src={imageUrl(p)} alt="" />{/each}</div>
</div>
<div class="foot">
  <span class="hint">Tampi is only reading your photos. Nothing moves until you review.</span>
  <span class="grow"></span>
  <button type="button" class="btn ghost" disabled={comparing} onclick={cancel}>Cancel</button>
  <button type="button" class="btn secondary" disabled={comparing} onclick={togglePause}>{paused ? 'Resume' : 'Pause'}</button>
</div>
<Confirm bind:this={confirm} />
