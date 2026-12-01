<script lang="ts">
  import type { ApplyResult, Dataset, Settings } from './lib/api'
  import Home from './screens/Home.svelte'
  import Setup from './screens/Setup.svelte'

  type Screen = 'home' | 'setup' | 'scanning' | 'review' | 'done'

  let screen = $state<Screen>('home')
  // Shared by every screen; the screen tasks fill them in.
  let dataset = $state<Dataset | null>(null)
  let settings = $state<Settings>({ classes: [], sensitivity: 'balanced', keep: 'resolution', mode: 'fast', dest: '' })
  let result = $state<ApplyResult | null>(null)
  let Kit = $state<typeof import('./dev/Kit.svelte').default | null>(null)

  // A new dataset resets what depended on the old one; sensitivity, keep and mode stay.
  function opened(d: Dataset) {
    dataset = d
    settings.classes = d.classes.map((c) => c.name)
    settings.dest = d.default_dest ?? ''
    screen = 'setup'
  }

  if (import.meta.env.DEV) {
    // ?screen=kit or ?screen=<name> opens that screen directly, with the dev mock's state.
    const q = new URLSearchParams(location.search).get('screen')
    if (q === 'kit') import('./dev/Kit.svelte').then((m) => (Kit = m.default))
    else if (q)
      import('./lib/dev-mock').then((m) => {
        ;[dataset, settings, result, screen] = [m.dataset, m.settings, m.result, q as Screen]
      })
  }
</script>

{#if Kit}
  <Kit />
{:else}
  <main class="body" data-screen={screen} data-ready={screen === 'home' || (dataset && result) ? '' : undefined}>
    {#if screen === 'home'}
      <Home onopen={opened} />
    {:else if screen === 'setup' && dataset}
      <Setup {dataset} bind:settings onback={() => (screen = 'home')} onscan={() => (screen = 'scanning')} />
    {/if}
  </main>
{/if}
