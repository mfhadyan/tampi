<script lang="ts">
  import { DINOV3, MIT, SUMMARY } from '../lib/licenses'

  let dialog: HTMLDialogElement
  let opener: HTMLElement | null = null

  export function show() {
    opener = document.activeElement as HTMLElement | null
    dialog.showModal()
  }

  // Native dialogs restore focus on close in most webviews; do it by hand so WKWebView does the same.
  function closed() {
    opener?.focus()
    opener = null
  }
</script>

<dialog bind:this={dialog} class="confirm licenses" aria-labelledby="licenses-title" onclose={closed}>
  <h2 id="licenses-title">Licenses</h2>
  <p>{SUMMARY}</p>
  <h3>Tampi (MIT)</h3>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -- a scroll area must be reachable by keyboard -->
  <pre tabindex="0">{MIT}</pre>
  <h3>DINOv3 model</h3>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -- a scroll area must be reachable by keyboard -->
  <pre tabindex="0">{DINOV3}</pre>
  <div class="row2">
    <button type="button" class="btn secondary" onclick={() => dialog.close()}>Close</button>
  </div>
</dialog>
