<script lang="ts">
  import type { Skip } from '../lib/api'
  import { count } from '../lib/format'

  let { items }: { items: Skip[] } = $props()

  let dialog: HTMLDialogElement
  let opener: HTMLButtonElement
</script>

<button bind:this={opener} type="button" class="btn ghost sm" onclick={() => dialog.showModal()}>{count(items.length)} unreadable {items.length === 1 ? 'image' : 'images'}</button>
<!-- Focus goes back by hand, as in Licenses: WKWebView does not always do it. -->
<dialog bind:this={dialog} class="confirm licenses" aria-labelledby="unreadable-title" onclose={() => opener.focus()}>
  <h2 id="unreadable-title">Images that could not be read</h2>
  <p>These were not compared with anything, so duplicates among them were not found. They stay in the dataset.</p>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex: a scrolling region must be reachable by keyboard to be scrolled -->
  <div class="skips" role="region" tabindex="0" aria-label="Images that could not be read">
    <ul>{#each items as s (s.path)}<li><span class="fn" title={s.path}>{s.path}</span><span class="why">{s.reason}</span></li>{/each}</ul>
  </div>
  <div class="row2">
    <button type="button" class="btn secondary" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>
