<script lang="ts">
  import { imageUrl, type Row } from '../lib/api'
  import { className, fileName, pct } from '../lib/format'

  let { row, cur, low, note, seen, disabled, onselect, onkeep, onswap }: {
    row: Row; cur: boolean; low: boolean; note: string | null; seen: boolean; disabled: boolean
    onselect: () => void; onkeep: () => void; onswap: () => void
  } = $props()
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (keys act on the current row from the window: ↑/↓ select) -->
<div class="row" class:cur class:seen onclick={onselect} onfocusin={onselect}>
  <div class="ph"><img src={imageUrl(row.keeper_src)} alt="Kept: {fileName(row.keeper)}" loading="lazy" decoding="async" /><span class="tag keep">Keep</span></div>
  <div class="ph" class:stays={row.kept_back}>
    <img src={imageUrl(row.src)} alt={fileName(row.rel_path)} loading="lazy" decoding="async" />
    <span class="tag {row.kept_back ? 'stay' : 'move'}">{row.kept_back ? 'Stays' : 'Move'}</span>
  </div>
  <div class="info2">
    <span class="sim" class:low>{pct(row.cosine)} similar</span>
    <span>{className(row.class)}</span>
    <span class="name">{fileName(row.keeper)}<br />{fileName(row.rel_path)}</span>
    {#if note}<span class="note">{note}</span>{/if}
    {#if seen && !cur}<span class="seen-l"><svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2.5 6.5l2.2 2.2 4.8-5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>Reviewed</span>{/if}
    <div class="acts">
      <button type="button" class="btn secondary sm" {disabled} title={row.kept_back ? 'Move the right photo after all.' : 'Both photos stay in the dataset.'} onclick={onkeep}>{row.kept_back ? 'Move it' : 'Keep both'} <span class="kbd">K</span></button>
      <button type="button" class="btn secondary sm" {disabled} title="The right photo stays and the left one moves instead." onclick={onswap}>Keep the other one <span class="kbd">S</span></button>
    </div>
  </div>
</div>
