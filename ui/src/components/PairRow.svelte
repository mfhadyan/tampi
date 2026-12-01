<script lang="ts">
  import { imageUrl, type Row } from '../lib/api'
  import { fileName, pct } from '../lib/format'

  let { row, cur, low, note, disabled, onselect, onkeep, onswap }: {
    row: Row; cur: boolean; low: boolean; note: string | null; disabled: boolean
    onselect: () => void; onkeep: () => void; onswap: () => void
  } = $props()
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (keys act on the current row from the window: ↑/↓ select) -->
<div class="row" class:cur onclick={onselect} onfocusin={onselect}>
  <div class="ph"><img src={imageUrl(row.keeper_src)} alt="Kept: {fileName(row.keeper)}" loading="lazy" decoding="async" /><span class="tag keep">Keep</span></div>
  <div class="ph" class:stays={row.kept_back}>
    <img src={imageUrl(row.src)} alt={fileName(row.rel_path)} loading="lazy" decoding="async" />
    <span class="tag {row.kept_back ? 'stay' : 'move'}">{row.kept_back ? 'Stays' : 'Move'}</span>
  </div>
  <div class="info2">
    <span class="sim" class:low>{pct(row.cosine)} similar</span>
    <span>{row.class}</span>
    <span class="name">{fileName(row.keeper)}<br />{fileName(row.rel_path)}</span>
    {#if note}<span class="note">{note}</span>{/if}
    <div class="acts">
      <button type="button" class="btn secondary sm" {disabled} onclick={onkeep}>{row.kept_back ? 'Move it' : 'Keep both'} <span class="kbd">K</span></button>
      <button type="button" class="btn secondary sm" {disabled} onclick={onswap}>Swap <span class="kbd">S</span></button>
    </div>
  </div>
</div>
