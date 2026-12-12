<script lang="ts">
  // Dev-only: the shared controls in the places that break tooltips (page edges, a scrolling panel) for the evidence checks.
  import Confirm from '../components/Confirm.svelte'
  import Info from '../components/Info.svelte'
  import Segmented from '../components/Segmented.svelte'
  import { fileName, shortPath } from '../lib/format'

  let mode = $state<'fast' | 'light' | 'background'>('fast')
  let sens = $state<'strict' | 'balanced' | 'loose'>('balanced')
  let confirm: Confirm
  let answer = $state('')
</script>

<main class="body kit" data-screen="kit" style="padding:0">
  <div class="rtop" style="justify-content:space-between;padding-top:0;padding-bottom:0;border:0">
    <span class="lab">Top edge <Info label="About the top edge" text="This tip flips below the button because there is no room above it." /></span>
    <span class="lab">Top right <Info label="About the right edge" text="This tip is pulled back inside the right edge of the window." /></span>
  </div>
  <div style="padding:0 24px;display:flex;flex-direction:column;gap:20px">
    <h3 class="h3">Scrolling panel</h3>
    <div class="panel">
      {#each [1, 2, 3, 4, 5, 6, 7, 8] as n}
        <p class="lab" style="display:flex">Row {n} <Info label="About row {n}" text="A tip inside a scrolling panel is not clipped by it." /></p>
      {/each}
    </div>
    <div class="opts">
      <div class="field"><span class="lab">Speed <Info label="About speed" text="Fast uses every core; Light uses half; Background leaves the computer usable." /></span>
        <Segmented legend="Speed" name="mode" bind:value={mode} width="var(--ctl)" options={[{ value: 'fast', label: 'Fast' }, { value: 'light', label: 'Light' }, { value: 'background', label: 'Background' }]} /></div>
      <div class="field"><span class="lab">Sensitivity</span>
        <Segmented legend="Sensitivity" name="sens" bind:value={sens} width="var(--ctl)" options={[{ value: 'strict', label: 'Strict' }, { value: 'balanced', label: 'Balanced' }, { value: 'loose', label: 'Loose' }]} /></div>
      <div class="field"><span class="lab">Keep</span>
        <select class="select" aria-label="Keep"><option>Best resolution</option><option>Sharpest</option></select></div>
      <div class="field"><span class="lab">Move to</span>
        <div class="folder"><span>{shortPath('D:\\Datasets\\RiceLeafDiseaseBD\\Original images')}</span></div></div>
    </div>
    <div class="row2">
      <button class="btn secondary" onclick={async () => (answer = (await confirm.ask({ title: 'Move 91 files?', body: 'They go to the duplicates folder. You can undo this.', confirm: 'Move files', cancel: 'Cancel' })) ? 'yes' : 'no')}>Ask</button>
      <button class="btn primary">Primary</button>
      <button class="btn ghost sm">Ghost</button>
      <span class="tag move">Move</span> <span class="tag keep">Keep</span>
      <span class="c" data-answer>{answer}</span> <span class="c">{fileName('Blast/blast_773.jpg')}</span>
    </div>
  </div>
  <div class="foot">
    <span class="lab">Bottom edge <Info label="About the bottom edge" text="This tip sits above the button, in the top layer, over everything." /></span>
  </div>
  <Confirm bind:this={confirm} />
</main>
