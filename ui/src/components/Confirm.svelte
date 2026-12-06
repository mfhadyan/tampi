<script lang="ts">
  type Ask = { title: string; body: string; confirm: string; cancel: string }

  let dialog: HTMLDialogElement
  let text = $state<Ask>({ title: '', body: '', confirm: '', cancel: '' })
  let done: ((ok: boolean) => void) | null = null

  export function ask(a: Ask) {
    text = a
    dialog.showModal()
    return new Promise<boolean>((resolve) => (done = resolve))
  }

  // Esc fires `cancel` (synchronously) and then closes: both resolve false. `close` events were not reliably delivered in the dev pane.
  // Resolve from the click itself: Chromium did not always fire `close` for a form-method=dialog submit.
  function finish(ok: boolean) {
    done?.(ok)
    done = null
    if (dialog.open) dialog.close()
  }
</script>

<dialog bind:this={dialog} class="confirm" aria-labelledby="confirm-title" aria-describedby="confirm-body" oncancel={() => finish(false)} onclose={() => finish(false)}>
  <h2 id="confirm-title">{text.title}</h2>
  <p id="confirm-body">{text.body}</p>
  <div class="row2">
    <button type="button" class="btn secondary" onclick={() => finish(false)}>{text.cancel}</button>
    <button type="button" class="btn primary" onclick={() => finish(true)}>{text.confirm}</button>
  </div>
</dialog>
