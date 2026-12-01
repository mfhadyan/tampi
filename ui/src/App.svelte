<script lang="ts">
  import type { ApplyResult, Dataset, ReviewData, Settings } from './lib/api'
  import Home from './screens/Home.svelte'
  import Setup from './screens/Setup.svelte'
  import Scanning from './screens/Scanning.svelte'
  import { resetFor } from './lib/setup'

  type Screen = 'home' | 'setup' | 'scanning' | 'review' | 'done'

  let screen = $state<Screen>('home')
  // Shared by every screen; the screen tasks fill them in.
  let dataset = $state<Dataset | null>(null)
  let settings = $state<Settings>({ classes: [], sensitivity: 'balanced', keep: 'resolution', mode: 'fast', dest: '' })
  let result = $state<ApplyResult | null>(null)
  let reviewData = $state<ReviewData | null>(null) // Review (Task 12) reads it
  let homeReady = $state(false)
  // One plain line for the Setup footer; later screens hand a scan or review error back through it.
  let error = $state('')
  let Kit = $state<typeof import('./dev/Kit.svelte').default | null>(null)

  // A new dataset resets what depended on the old one; sensitivity, keep and mode stay.
  function opened(d: Dataset) {
    dataset = d
    settings = resetFor(settings, d)
    error = ''
    screen = 'setup'
  }

  if (import.meta.env.DEV) {
    // ?screen=kit or ?screen=<name> opens that screen directly, with the dev mock's state.
    const q = new URLSearchParams(location.search).get('screen')
    if (q === 'kit') import('./dev/Kit.svelte').then((m) => (Kit = m.default))
    else if (q)
      import('./lib/dev-mock').then((m) => {
        ;[dataset, settings, result, screen] = [m.dataset, m.settings, m.result, q as Screen]
        if (new URLSearchParams(location.search).get('state') === 'footererr') error = 'Could not start the scan: the model failed to load.'
      })
  }
</script>

{#if Kit}
  <Kit />
{:else}
  <main class="body" data-screen={screen} data-ready={(screen === 'home' ? homeReady : dataset && result) ? '' : undefined}>
    {#if screen === 'home'}
      <Home onopen={opened} bind:ready={homeReady} />
    {:else if screen === 'setup' && dataset}
      <Setup {dataset} bind:settings {error} onback={() => (screen = 'home')} onscan={() => { error = ''; screen = 'scanning' }} />
    {:else if screen === 'scanning' && dataset}
      <Scanning {dataset} {settings} oncancel={() => (screen = 'setup')} ondone={(d) => { reviewData = d; screen = 'review' }} onerror={(m) => { error = m; screen = 'setup' }} />
    {/if}
  </main>
{/if}
