export type KeyAct = 'prev' | 'next' | 'pageprev' | 'pagenext' | 'keep' | 'swap' | 'large'
type Key = { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean }
/** The element a key landed on: its tagName, and `ring` when its focus ring shows (focus came from the keyboard; a click shows none). */
export type Target = { tag: string; ring: boolean }

const ACTS: Record<string, KeyAct> = { ArrowUp: 'prev', ArrowDown: 'next', PageUp: 'pageprev', PageDown: 'pagenext', k: 'keep', s: 'swap', ' ': 'large' }
const FIELDS = ['INPUT', 'SELECT', 'TEXTAREA']
const REPEATS: (KeyAct | null)[] = ['prev', 'next', 'pageprev', 'pagenext'] // a held ↑ ↓ PgUp PgDn keeps moving

/** What a key does on Review, or null to leave it to the browser. */
export function keyAct(e: Key, t: Target, dialogOpen: boolean): KeyAct | null {
  if (dialogOpen || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || FIELDS.includes(t.tag)) return null
  const act = ACTS[e.key.length === 1 ? e.key.toLowerCase() : e.key] ?? null
  // Space presses a button only when its ring shows which one; a clicked button has none, so Space views the ringed pair.
  if (act === 'large' && t.tag === 'BUTTON' && t.ring) return null
  if (e.repeat && !REPEATS.includes(act)) return null // a held K or S would toggle back and forth
  return act
}

/** ↑/↓ moves the ring away from a focused button, so it lets go: Space or Enter must not press a control the ring left. */
export const dropFocus = (act: KeyAct, t: Target) => (act === 'prev' || act === 'next') && t.tag === 'BUTTON'
