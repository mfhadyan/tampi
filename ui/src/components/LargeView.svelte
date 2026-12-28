<script lang="ts">
  import { tick } from 'svelte'
  import { imageUrl, type Row } from '../lib/api'
  import { className, fileName, pct } from '../lib/format'

  let dialog: HTMLDialogElement
  let row = $state<Row | null>(null)

  export async function show(r: Row) {
    row = r
    await tick() // render first, so showModal() focuses Close and not the dialog box
    dialog.showModal()
  }
</script>

<!-- Esc closes a modal dialog natively. -->
<dialog bind:this={dialog} class="large" aria-labelledby="large-title">
  {#if row}
    <h2 id="large-title"><span class="sim">{pct(row.cosine)} similar</span> · {className(row.class)}</h2>
    <div class="pair">
      <figure>
        <div class="frame"><img src={imageUrl(row.keeper_src)} alt="Kept: {fileName(row.keeper)}" decoding="async" /></div>
        <figcaption><span class="tag keep">Keep</span><span class="fn">{fileName(row.keeper)}</span></figcaption>
      </figure>
      <figure>
        <div class="frame"><img src={imageUrl(row.src)} alt={fileName(row.rel_path)} decoding="async" /></div>
        <figcaption><span class="tag {row.kept_back ? 'stay' : 'move'}">{row.kept_back ? 'Stays' : 'Move'}</span><span class="fn">{fileName(row.rel_path)}</span></figcaption>
      </figure>
    </div>
    <div class="row2"><button type="button" class="btn secondary" onclick={() => dialog.close()}>Close</button></div>
  {/if}
</dialog>
