<script lang="ts">
  import type { ApplyResult, Dataset, ReviewData, Settings } from './lib/api'
  import Home from './screens/Home.svelte'
  import Setup from './screens/Setup.svelte'
  import Scanning from './screens/Scanning.svelte'
  import Review from './screens/Review.svelte'
  import Done from './screens/Done.svelte'
  import Confirm from './components/Confirm.svelte'
  import { getCurrentWindow } from '@tauri-apps/api/window'
  import { closeStep } from './lib/done'
  import { keepFor, resetFor } from './lib/setup'

  type Screen = 'home' | 'setup' | 'scanning' | 'review' | 'done'

  let screen = $state<Screen>('home')
  // Shared by every screen; the screen tasks fill them in.
  let dataset = $state<Dataset | null>(null)
  let settings = $state<Settings>({ classes: [], sensitivity: 'balanced', keep: 'resolution', mode: 'fast', dest: '' })
  let result = $state<ApplyResult | null>(null)
  let reviewData = $state<ReviewData | null>(null) // set by Scanning, read by Review
  let changes = $state(0) // Review's unapplied edits; the close-window prompt (Task 13) asks when above 0
  let moving = $state(false) // Review's Move or Done's Undo is running: the window must not close
  let note = $state('') // one line shown when a close was refused
  $effect(() => {
    if (!moving) note = ''
  })
  let review = $state<ReturnType<typeof Review>>()
  let dest = $state('') // where a move went: Done's Undo needs it even when the move failed part-way
  let homeReady = $state(false)
  // One plain line: a scan or review error for the Setup footer, or a failed move for Done.
  let error = $state('')
  let confirm: ReturnType<typeof Confirm>
  let closing = false // a second close request while the prompt is open must not ask again
  let Kit = $state<typeof import('./dev/Kit.svelte').default | null>(null)

  // A new dataset resets what depended on the old one; sensitivity, keep and mode stay.
  function opened(d: Dataset) {
    dataset = d
    settings = resetFor(settings, d)
    error = ''
    screen = 'setup'
  }

  // Scan again re-reads the folder: new counts, same settings.
  function rescanned(d: Dataset) {
    dataset = d
    settings = keepFor(settings, d)
    error = ''
    screen = 'setup'
  }

  // Closing the window: never during a move or undo; Review with unapplied edits asks first; anywhere else it closes as it would.
  async function closeRequested(e: { preventDefault: () => void }) {
    let step = closeStep(screen, changes, moving, review?.isEditing() ?? false)
    if (step.kind === 'allow') return
    e.preventDefault() // synchronous: the window stays until we decide
    if (step.kind === 'busy') {
      note = step.line
      return
    }
    if (closing) return
    closing = true
    try {
      if (step.kind === 'settle') {
        await review?.settled() // the edit lands first, so it is counted
        step = closeStep(screen, changes, moving, false)
        if (step.kind === 'busy') note = step.line
      }
      if (step.kind === 'allow' || (step.kind === 'ask' && (await confirm.ask(step.ask)))) await getCurrentWindow().destroy()
    } catch {
      // outside Tauri (the dev browser) there is no window to destroy
    } finally {
      closing = false
    }
  }
  // Only a real Tauri window has close events; the dev mock fakes the IPC but not the window.
  try {
    if (!(window as any).__TAMPI_MOCK__) getCurrentWindow().onCloseRequested(closeRequested).catch(() => {})
  } catch {
    // no window object here (plain browser)
  }

  if (import.meta.env.DEV) {
    ;(window as any).tampiClose = () => closeRequested({ preventDefault() {} }) // evidence: the real close event cannot fire in a browser
    // ?screen=kit or ?screen=<name> opens that screen directly, with the dev mock's state.
    const q = new URLSearchParams(location.search).get('screen')
    if (q === 'kit') import('./dev/Kit.svelte').then((m) => (Kit = m.default))
    else if (q)
      import('./lib/dev-mock').then((m) => {
        ;[dataset, settings, result, reviewData, screen] = [m.dataset, m.settings, m.result, m.reviewData(), q as Screen]
        dest = m.result.dest
        if (new URLSearchParams(location.search).get('state') === 'failed') [result, error] = [null, 'Could not move Blast/Blast_1000.jpg: the file is open in another program. 3 files were moved before this error.']
        if (new URLSearchParams(location.search).get('state') === 'moving') moving = true // then tampiClose() shows the refusal line
        if (new URLSearchParams(location.search).get('state') === 'footererr') error = 'Could not start the scan: the model failed to load.'
      })
  }
</script>

{#if Kit}
  <Kit />
{:else}
  <main class="body" data-screen={screen} data-ready={(screen === 'home' ? homeReady : screen === 'review' ? reviewData : screen === 'done' ? dataset && (result || error) : dataset && result) ? '' : undefined}>
    {#if screen === 'home'}
      <Home onopen={opened} bind:ready={homeReady} />
    {:else if screen === 'setup' && dataset}
      <Setup {dataset} bind:settings {error} onback={() => (screen = 'home')} onscan={() => { error = ''; screen = 'scanning' }} />
    {:else if screen === 'scanning' && dataset}
      <Scanning {dataset} {settings} oncancel={() => (screen = 'setup')} ondone={(d) => { reviewData = d; screen = 'review' }} onerror={(m) => { error = m; screen = 'setup' }} />
    {:else if screen === 'review' && dataset && reviewData}
      <Review bind:this={review} {dataset} data={reviewData} bind:settings bind:changes bind:moving
        onback={() => { changes = 0; screen = 'setup' }}
        onmoved={(r) => { changes = 0; moving = false; result = r; dest = r.dest; error = ''; screen = 'done' }}
        onfailed={(m) => { changes = 0; moving = false; result = null; dest = reviewData!.dest; error = m; screen = 'done' }} />
    {:else if screen === 'done' && dataset}
      <Done {dataset} {result} {dest} {error} bind:moving onrescan={rescanned} />
    {/if}
  </main>
{/if}
{#if note}<p class="notice" role="status">{note}</p>{/if}
<Confirm bind:this={confirm} />
