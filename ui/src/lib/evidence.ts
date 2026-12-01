// Dev-only: measures the current screen against the UI rules. Never imported in a production build.
type RGB = [number, number, number]
export type Check = { name: string; pass: boolean; failures: { target: string; value: string | number }[]; note?: string }
export type Report = {
  screen: string
  scheme: 'light' | 'dark'
  width: number
  height: number
  engine: string
  checks: Check[]
}

// ---- pure helpers ----

/** Computed or hex colour to [r,g,b]; null when fully transparent or unreadable. */
export function parseColor(c: string): RGB | null {
  const hex = /^#([0-9a-f]{6})$/i.exec(c.trim())
  if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16)) as RGB
  const rgb = /^rgba?\(([^)]+)\)$/.exec(c.trim())
  if (rgb) {
    const [r, g, b, a = '1'] = rgb[1].split(/[,/\s]+/).filter(Boolean)
    return parseFloat(a) === 0 ? null : [+r, +g, +b]
  }
  const srgb = /^color\(srgb ([^)]+)\)$/.exec(c.trim()) // what Chromium reports for color-mix()
  if (srgb) {
    const [r, g, b, a = '1'] = srgb[1].split(/[\s/]+/).filter(Boolean)
    return parseFloat(a) === 0 ? null : ([r, g, b].map((v) => Math.round(parseFloat(v) * 255)) as RGB)
  }
  return null
}

const lin = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
const lum = ([r, g, b]: RGB) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)

export function contrast(a: string | RGB, b: string | RGB) {
  const [x, y] = [a, b].map((c) => lum(typeof c === 'string' ? parseColor(c)! : c)).sort((p, q) => q - p)
  return (x + 0.05) / (y + 0.05)
}

export function percentile(values: number[], p: number) {
  const s = [...values].sort((a, b) => a - b)
  return s[Math.max(0, Math.ceil(p * s.length) - 1)]
}

/** Rects on one line: all tops within 0.5px. */
export const oneLine = (rects: { top: number }[]) => {
  const tops = rects.map((r) => r.top)
  return Math.max(...tops) - Math.min(...tops) <= 0.5
}

// ---- DOM measurement ----

const all = <T extends Element>(sel: string) => [...document.querySelectorAll<T>(sel)]
const visible = (el: Element) => {
  const r = el.getBoundingClientRect()
  return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden'
}
const name = (el: Element) => {
  const t = (el.textContent ?? '').trim().replace(/\s+/g, ' ').slice(0, 24)
  return `${el.tagName.toLowerCase()}${el.className && typeof el.className === 'string' ? '.' + el.className.trim().split(/\s+/).join('.') : ''}${t ? ` "${t}"` : ''}`
}
const check = (n: string, failures: Check['failures']): Check => ({ name: n, pass: failures.length === 0, failures })

/** First ancestor (starting at `el`) with a painted background. */
function backdrop(el: Element | null): RGB {
  for (; el; el = el.parentElement) {
    const c = parseColor(getComputedStyle(el).backgroundColor)
    if (c) return c
  }
  return matchMedia('(prefers-color-scheme: dark)').matches ? [14, 14, 13] : [255, 255, 255]
}

function segments() {
  const f: Check['failures'] = []
  for (const s of all('fieldset.seg')) {
    const w = [...s.querySelectorAll('label')].map((l) => l.getBoundingClientRect().width)
    if (Math.max(...w) - Math.min(...w) > 1) f.push({ target: name(s), value: w.map((x) => x.toFixed(1)).join(' / ') })
  }
  return check('segments', f)
}

function controls() {
  const f: Check['failures'] = []
  const ctl = all('.field').map((fl) => fl.lastElementChild as HTMLElement).filter(Boolean)
  const lefts = ctl.map((c) => c.getBoundingClientRect().left)
  if (lefts.length && Math.max(...lefts) - Math.min(...lefts) > 1) f.push({ target: 'left edges', value: lefts.map((x) => x.toFixed(1)).join(' / ') })
  for (const c of ctl) {
    const w = c.getBoundingClientRect().width
    if (Math.abs(w - 264) > 1) f.push({ target: name(c), value: w.toFixed(1) })
  }
  return check('controls', f)
}

function nowrap() {
  const f: Check['failures'] = []
  const sel = '.lab, .btn, .seg label, .tag, .h3, .side a, .side button, .recent .t'
  for (const el of all(sel).filter(visible)) {
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (!n.textContent?.trim() || n.parentElement?.closest('.tip')) continue // tips may wrap
      const range = document.createRange()
      range.selectNodeContents(n)
      const rects = [...range.getClientRects()]
      if (rects.length && !oneLine(rects)) f.push({ target: name(el), value: `${rects.length} rects` })
    }
  }
  return check('nowrap', f)
}

function sizes() {
  const f: Check['failures'] = []
  for (const el of all('button, select, .seg label, label.cls').filter(visible)) {
    const h = el.getBoundingClientRect().height
    if (h < 30) f.push({ target: name(el), value: `${h.toFixed(1)}px < 30` })
  }
  for (const el of all('.btn:not(.sm), select, .folder span').filter(visible)) {
    const h = el.getBoundingClientRect().height
    if (h < 36) f.push({ target: name(el), value: `${h.toFixed(1)}px < 36` })
  }
  return check('sizes', f)
}

function contrastText() {
  const f: Check['failures'] = []
  for (const el of all('body *').filter(visible)) {
    if (el.closest(':disabled, [aria-disabled="true"], .tip:not(.open)')) continue
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim())
    if (!own) continue
    const cs = getComputedStyle(el)
    const fg = parseColor(cs.color)
    if (!fg) continue
    const size = parseFloat(cs.fontSize)
    const large = size >= 24 || (size >= 18.66 && +cs.fontWeight >= 700)
    const ratio = contrast(fg, backdrop(el))
    if (ratio < (large ? 3 : 4.5)) f.push({ target: name(el), value: ratio.toFixed(2) })
  }
  return check('contrast-text', f)
}

function contrastEdges() {
  const f: Check['failures'] = []
  for (const el of all('select, .folder span, fieldset.seg, .btn.secondary, .info').filter(visible)) {
    // .info draws its ring on ::before so its button can be a 30px target
    const ring = el.matches('.info') ? getComputedStyle(el, '::before') : getComputedStyle(el)
    const edge = parseColor(ring.borderTopColor)
    const ratio = edge && parseFloat(ring.borderTopWidth) > 0 ? contrast(edge, backdrop(el.parentElement)) : 0
    if (ratio < 3) f.push({ target: name(el), value: ratio.toFixed(2) })
  }
  return check('contrast-edges', f)
}

// a hidden pane never runs animation frames, so settle on a timer too
const frame = () => new Promise<void>((r) => { requestAnimationFrame(() => r()); setTimeout(r, 50) })
const isOpen = (tip: HTMLElement) => tip.classList.contains('open') && ('showPopover' in tip ? tip.matches(':popover-open') : true)

async function tooltips() {
  const f: Check['failures'] = []
  let unfocused = false
  for (const wrap of all<HTMLElement>('.tipw').filter(visible)) {
    const btn = wrap.querySelector<HTMLElement>('.info')!
    const tip = wrap.querySelector<HTMLElement>('.tip')
    const id = name(btn)
    if (!tip) { f.push({ target: id, value: 'no .tip inside .tipw' }); continue }
    if (tip.getAttribute('role') !== 'tooltip' || tip.getAttribute('popover') !== 'manual' || !tip.id || btn.getAttribute('aria-describedby') !== tip.id)
      f.push({ target: id, value: 'role / popover / aria-describedby wiring' })
    btn.scrollIntoView({ block: 'nearest' })
    await frame(); await frame()
    wrap.dispatchEvent(new PointerEvent('pointerenter'))
    if (!isOpen(tip)) f.push({ target: id, value: 'pointerenter did not open' })
    else {
      const r = tip.getBoundingClientRect()
      if (r.left < 0 || r.top < 0 || r.right > innerWidth || r.bottom > innerHeight) f.push({ target: id, value: `outside viewport ${[r.left, r.top, r.right, r.bottom].map(Math.round)}` })
      const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)
      if (!at || !tip.contains(at)) f.push({ target: id, value: 'covered at its centre' })
      if (!wrap.contains(tip)) f.push({ target: id, value: 'tip is not inside .tipw, so it cannot be hovered' })
    }
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    if (isOpen(tip)) f.push({ target: id, value: 'Escape did not close' })
    ;(document.activeElement as HTMLElement | null)?.blur() // focusing the focused element fires nothing
    btn.focus()
    // A document without focus (a background pane) fires no focus events; the Tab walk covers real focus.
    if (!document.hasFocus()) { btn.dispatchEvent(new FocusEvent('focus')); unfocused = true }
    await frame(); await frame() // focus may scroll the button into view; the tip must survive that
    if (!isOpen(tip)) f.push({ target: id, value: 'focus did not open' })
    btn.blur()
    if (!document.hasFocus()) btn.dispatchEvent(new FocusEvent('blur'))
    if (isOpen(tip)) f.push({ target: id, value: 'blur did not close' })
    wrap.dispatchEvent(new PointerEvent('pointerleave'))
  }
  return { ...check('tooltips', f), note: unfocused ? 'document had no focus: focus and blur were dispatched, not native' : undefined }
}

function motion() {
  const ok = [...document.styleSheets].some((s) =>
    [...s.cssRules].some(
      (r) =>
        r instanceof CSSMediaRule &&
        /prefers-reduced-motion:\s*reduce/.test(r.conditionText) &&
        [...r.cssRules].some((x) => {
          // Chromium serialises `*::before` as `::before` and expands the shorthands, so read the longhands
          const { selectorText: sel, style } = x as CSSStyleRule
          return /(^|,\s*)\*/.test(sel) && /::before/.test(sel) && /::after/.test(sel) && style.getPropertyValue('transition-property') === 'none' && style.getPropertyValue('animation-name') === 'none'
        }),
    ),
  )
  return check('motion', ok ? [] : [{ target: 'stylesheets', value: 'no (prefers-reduced-motion: reduce) rule with transition/animation none on *, ::before, ::after' }])
}

const screenName = () => document.querySelector<HTMLElement>('[data-screen]')?.dataset.screen ?? 'unknown'

function layout() {
  const f: Check['failures'] = []
  const d = document.documentElement
  if (d.scrollWidth > innerWidth) f.push({ target: 'page', value: `scrollWidth ${d.scrollWidth} > ${innerWidth}` })
  if (screenName() === 'review')
    for (const ph of all('.ph').filter(visible)) {
      const w = ph.getBoundingClientRect().width
      if (w < 200) f.push({ target: name(ph), value: `${w.toFixed(0)}px < 200` })
    }
  return check('layout', f)
}

const engine = () => {
  const ua = navigator.userAgent
  if (/Chrome|Edg/.test(ua)) return '__TAURI_INTERNALS__' in window && !(window as any).__TAMPI_MOCK__ ? 'webview2' : 'chromium'
  return /AppleWebKit/.test(ua) ? 'webkit' : 'unknown'
}

export async function tampiEvidence(): Promise<Report> {
  return {
    screen: screenName(),
    scheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
    width: innerWidth,
    height: innerHeight,
    engine: engine(),
    checks: [segments(), controls(), nowrap(), sizes(), contrastText(), contrastEdges(), await tooltips(), motion(), layout()],
  }
}

/** The active element and its outline. A real Tab key moves focus; synthetic events do not. */
tampiEvidence.focused = () => {
  let el = document.activeElement as HTMLElement | null
  if (!el) return null
  let cs = getComputedStyle(el)
  const label = el.matches('input') ? el.closest('label') : null
  if (label && cs.outlineStyle === 'none') cs = getComputedStyle((el = label)) // segmented radios outline their label
  const width = parseFloat(cs.outlineWidth)
  return {
    target: name(el),
    outline: `${cs.outlineStyle} ${cs.outlineWidth} ${cs.outlineColor}`,
    dpr: devicePixelRatio,
    // Chromium floors a border or outline to whole device pixels (3px at 125% renders 2.4px), so 3px means floor(3 * dpr) device pixels
    pass: cs.outlineStyle === 'solid' && width >= Math.floor(3 * devicePixelRatio) / devicePixelRatio - 0.01,
  }
}

/** Scrolls `.queue` top to bottom at 2,000 px/s; pass is p95 <= 33 ms and maxBlankMs <= 1000. */
export async function tampiScrollTest() {
  const q = document.querySelector<HTMLElement>('.queue')
  if (!q) throw new Error('no .queue on this screen')
  const seen = new Map<HTMLImageElement, number>()
  const blank: number[] = []
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      const img = e.target as HTMLImageElement
      if (!e.isIntersecting || seen.has(img)) continue
      const t0 = performance.now()
      seen.set(img, t0)
      img.decode().then(() => blank.push(performance.now() - t0), () => blank.push(performance.now() - t0))
    }
  }, { root: q })
  const watch = () => q.querySelectorAll('img').forEach((i) => io.observe(i))
  watch()
  q.scrollTop = 0
  await frame()
  const max = q.scrollHeight - q.clientHeight
  const times: number[] = []
  const start = performance.now()
  let last = start
  while (q.scrollTop < max) {
    await frame()
    const now = performance.now()
    times.push(now - last)
    last = now
    q.scrollTop = Math.min(max, ((now - start) * 2000) / 1000)
    watch() // rows can mount while scrolling
  }
  await new Promise((r) => setTimeout(r, 1200))
  io.disconnect()
  const pending = [...seen].length - blank.length // never decoded: count the whole wait
  return {
    frames: times.length,
    p50: percentile(times, 0.5),
    p95: percentile(times, 0.95),
    maxBlankMs: Math.max(0, ...blank, pending > 0 ? 1200 : 0),
    images: seen.size,
  }
}

export function install() {
  Object.assign(window, { tampiEvidence, tampiScrollTest })
}
