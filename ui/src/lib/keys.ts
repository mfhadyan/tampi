export type KeyAct = 'prev' | 'next' | 'keep' | 'swap' | 'large'
type Key = { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean }

const ACTS: Record<string, KeyAct> = { ArrowUp: 'prev', ArrowDown: 'next', k: 'keep', s: 'swap', ' ': 'large' }
const FIELDS = ['INPUT', 'SELECT', 'TEXTAREA']

/** What a key does on Review, or null to leave it to the browser. `tag` is the event target's tagName. */
export function keyAct(e: Key, tag: string, dialogOpen: boolean): KeyAct | null {
  if (dialogOpen || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || FIELDS.includes(tag)) return null
  const act = ACTS[e.key.length === 1 ? e.key.toLowerCase() : e.key] ?? null
  if (act === 'large' && tag === 'BUTTON') return null // Space presses a focused button, as everywhere else
  if (e.repeat && act !== 'prev' && act !== 'next') return null // a held K or S would toggle back and forth
  return act
}
