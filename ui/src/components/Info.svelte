<script lang="ts">
  import { tooltip } from '../lib/tooltip'

  let { label, text }: { label: string; text: string } = $props()
  const uid = $props.id()
  const id = `tip-${uid}`
</script>

<span class="tipw" use:tooltip>
  <button type="button" class="info" aria-label={label} aria-describedby={id}>i</button>
  <span class="tip" {id} role="tooltip" popover="manual">{text}</span>
</span>
