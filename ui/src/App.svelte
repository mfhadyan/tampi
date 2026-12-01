<script lang="ts">
  import type { ApplyResult, Dataset, Settings } from './lib/api'

  type Screen = 'home' | 'setup' | 'scanning' | 'review' | 'done'

  let screen = $state<Screen>('home')
  // Shared by every screen; the screen tasks fill them in.
  let dataset = $state<Dataset | null>(null)
  let settings = $state<Settings | null>(null)
  let result = $state<ApplyResult | null>(null)
  let Kit = $state<typeof import('./dev/Kit.svelte').default | null>(null)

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
  <main class="body" data-screen={screen} data-ready={dataset && settings && result ? '' : undefined}></main>
{/if}
