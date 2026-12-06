type Box = { top: number; bottom: number; left: number; width: number }

const GAP = 10
const MARGIN = 8

/** Above the button, flipped below near the top edge, clamped to the viewport; `ax` is the arrow's x inside the tip. */
export function placeTip(b: Box, t: { width: number; height: number }, viewportWidth: number) {
  let top = b.top - t.height - GAP
  const below = top < MARGIN
  if (below) top = b.bottom + GAP
  const left = Math.min(Math.max(MARGIN, b.left + b.width / 2 - t.width / 2), viewportWidth - t.width - MARGIN)
  return { top, left, below, ax: b.left + b.width / 2 - left }
}

// Safari before 17 has no Popover API; `.open` alone shows and hides the tip there (the tip is position:fixed).
const hasPopover = () => 'showPopover' in HTMLElement.prototype

function show(btn: HTMLElement, tip: HTMLElement) {
  if (hasPopover() && !tip.classList.contains('open')) (tip as any).showPopover()
  tip.classList.add('open')
  const p = placeTip(btn.getBoundingClientRect(), tip.getBoundingClientRect(), innerWidth)
  tip.style.top = `${p.top}px`
  tip.style.left = `${p.left}px`
  tip.style.setProperty('--ax', `${p.ax}px`)
  tip.classList.toggle('below', p.below)
}

function hide(tip: HTMLElement) {
  if (!tip.classList.contains('open')) return
  tip.classList.remove('open')
  if (hasPopover()) (tip as any).hidePopover()
}

/** On `.tipw`: shows its `.tip` on hover and keyboard focus; Esc or any scroll hides it. */
export function tooltip(wrap: HTMLElement) {
  const btn = wrap.querySelector<HTMLElement>('.info')!
  const tip = wrap.querySelector<HTMLElement>('.tip')!
  const on = () => show(btn, tip)
  const leave = () => { if (!btn.matches(':focus-visible')) hide(tip) }
  const off = () => hide(tip)
  // Focusing a button inside a scrolling panel scrolls it into view: follow the button instead of closing under the keyboard user.
  const scrolled = () => (document.activeElement === btn && tip.classList.contains('open') ? show(btn, tip) : hide(tip))
  const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') hide(tip) }
  wrap.addEventListener('pointerenter', on)
  wrap.addEventListener('pointerleave', leave)
  btn.addEventListener('focus', on)
  btn.addEventListener('blur', off)
  document.addEventListener('keydown', esc)
  document.addEventListener('scroll', scrolled, true)
  return {
    destroy() {
      wrap.removeEventListener('pointerenter', on)
      wrap.removeEventListener('pointerleave', leave)
      btn.removeEventListener('focus', on)
      btn.removeEventListener('blur', off)
      document.removeEventListener('keydown', esc)
      document.removeEventListener('scroll', scrolled, true)
      off()
    },
  }
}
