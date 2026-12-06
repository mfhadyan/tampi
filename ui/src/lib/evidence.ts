// Dev-only: measures the current screen against the UI rules. Never imported in a production build.
type RGB = [number, number, number]
export type RGBA = [number, number, number, number]
export type Failure = { target: string; value: string | number }
export type Check = {
  name: string
  pass: boolean
  /** false: the check has nothing to measure on this screen. `pass` is then false too: it proved nothing. */
  applies: boolean
  /** how many elements (or rules) were measured */
  measured: number
  failures: Failure[]
  note?: string
}
export type Report = {
  screen: string
  scheme: 'light' | 'dark'
  width: number
  height: number
  engine: string
  /** every check passed or does not apply */
  ok: boolean
  checks: Check[]
}

// ---- pure helpers ----

const clamp01 = (v: number) => Math.min(1, Math.max(0, v))
const encode = (v: number) => Math.round(255 * clamp01(v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055))
const decode = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)
const toRGB = (r: number, g: number, b: number): RGB => [encode(r), encode(g), encode(b)]

function oklab(L: number, a: number, b: number): RGB {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  return toRGB(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s)
}

function lab(L: number, a: number, b: number): RGB {
  const fy = (L + 16) / 116, fx = a / 500 + fy, fz = fy - b / 200
  const e = 216 / 24389, k = 24389 / 27
  const f = (t: number) => (t ** 3 > e ? t ** 3 : (116 * t - 16) / k)
  const X = f(fx) * 0.96422, Y = L > k * e ? fy ** 3 : L / k, Z = f(fz) * 0.82521 // D50 white
  return toRGB(3.1338561 * X - 1.6168667 * Y - 0.4906146 * Z, -0.9787684 * X + 1.9161415 * Y + 0.033454 * Z, 0.0719453 * X - 0.2289914 * Y + 1.4052427 * Z)
}

const hue = (s: string) => (parseFloat(s) * (s.endsWith('turn') ? 360 : s.endsWith('rad') ? 180 / Math.PI : s.endsWith('grad') ? 0.9 : 1) * Math.PI) / 180

/** Any colour a browser reports for a computed style, as [r,g,b,alpha 0-1]. Throws on a colour it cannot read: never skip one silently. */
export function parseRGBA(input: string): RGBA {
  const c = input.trim()
  const hex = /^#([0-9a-f]{3,8})$/i.exec(c)
  if (hex && [3, 6, 8].includes(hex[1].length)) {
    const h = hex[1].length === 3 ? [...hex[1]].map((x) => x + x).join('') : hex[1]
    const [r, g, b, a = 255] = [0, 2, 4, 6].slice(0, h.length / 2).map((i) => parseInt(h.slice(i, i + 2), 16))
    return [r, g, b, a / 255]
  }
  const m = /^([a-z0-9-]+)\((.*)\)$/i.exec(c)
  if (!m) throw new Error(`cannot read colour ${JSON.stringify(input)}`)
  const fn = m[1].toLowerCase()
  const [body, slash] = m[2].split('/')
  let p = body.trim().split(/[\s,]+/).filter(Boolean)
  let alpha = slash === undefined ? 1 : amount(slash.trim(), 1)
  if ((fn === 'rgb' || fn === 'rgba') && p.length === 4) alpha = amount(p.pop()!, 1)
  const bad = () => new Error(`cannot read colour ${JSON.stringify(input)}`)
  let rgb: RGB
  if (fn === 'rgb' || fn === 'rgba') {
    if (p.length !== 3) throw bad()
    rgb = p.map((v) => Math.round(amount(v, 255))) as RGB
  } else if (fn === 'oklab' && p.length === 3) rgb = oklab(amount(p[0], 1), amount(p[1], 0.4), amount(p[2], 0.4))
  else if (fn === 'oklch' && p.length === 3) {
    const C = amount(p[1], 0.4), h = hue(p[2])
    rgb = oklab(amount(p[0], 1), C * Math.cos(h), C * Math.sin(h))
  } else if (fn === 'lab' && p.length === 3) rgb = lab(amount(p[0], 100), amount(p[1], 125), amount(p[2], 125))
  else if (fn === 'lch' && p.length === 3) {
    const C = amount(p[1], 150), h = hue(p[2])
    rgb = lab(amount(p[0], 100), C * Math.cos(h), C * Math.sin(h))
  } else if (fn === 'color' && p.length === 4) {
    const [r, g, b] = p.slice(1).map((v) => amount(v, 1))
    if (p[0] === 'srgb') rgb = [r, g, b].map((v) => Math.round(255 * clamp01(v))) as RGB
    else if (p[0] === 'display-p3') {
      const [lr, lg, lb] = [r, g, b].map(decode)
      rgb = toRGB(1.2249401 * lr - 0.2249404 * lg, -0.0420569 * lr + 1.0420571 * lg, -0.0196376 * lr - 0.0786361 * lg + 1.0982735 * lb)
    } else throw bad()
  } else throw bad()
  if (rgb.some(Number.isNaN) || Number.isNaN(alpha)) throw bad()
  return [...rgb, clamp01(alpha)] as RGBA
}

/** A number, or a percentage of `full`; `none` is 0. */
function amount(s: string, full: number) {
  return s === 'none' ? 0 : s.endsWith('%') ? (parseFloat(s) / 100) * full : parseFloat(s)
}

/** Colour to [r,g,b]; null only when fully transparent. Throws when unreadable. */
export function parseColor(c: string): RGB | null {
  const [r, g, b, a] = parseRGBA(c)
  return a === 0 ? null : [r, g, b]
}

/** `fg` over an opaque `bg`. */
export const composite = ([r, g, b, a]: RGBA, bg: RGB): RGB => [r, g, b].map((v, i) => Math.round(v * a + bg[i] * (1 - a))) as RGB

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

/** A check that measured nothing, or does not apply, proves nothing: it does not pass. */
export function verdict(measured: number, failures: number, applies = true): { pass: boolean; note?: string } {
  if (!applies) return { pass: false, note: 'does not apply to this screen' }
  if (measured === 0) return { pass: false, note: 'not measured: nothing matched' }
  return { pass: failures === 0 }
}

/** Where the scroll test wants `.queue` after `elapsedMs`, at 2,000 px/s. */
export const scrollTarget = (elapsedMs: number) => (elapsedMs * 2000) / 1000

/** Done at the bottom (a fractional device pixel ratio clamps scrollTop below an integer max) or when it is taking too long. */
export const scrollDone = (top: number, max: number, elapsedMs: number) => top >= max - 1 || elapsedMs > (max / 2000) * 1000 + 3000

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
const check = (n: string, failures: Failure[], measured: number, applies = true, extra?: string): Check => {
  const v = verdict(measured, failures.length, applies)
  return { name: n, pass: v.pass, applies, measured, failures, note: [v.note, extra].filter(Boolean).join('; ') || undefined }
}

/** The colour behind `el`: its own and its ancestors' backgrounds, composited down to the first opaque one. */
function backdrop(el: Element | null): RGB {
  const layers: RGBA[] = []
  for (; el; el = el.parentElement) {
    const c = parseRGBA(getComputedStyle(el).backgroundColor)
    if (c[3] === 0) continue
    layers.push(c)
    if (c[3] === 1) break
  }
  let out: RGB = matchMedia('(prefers-color-scheme: dark)').matches ? [14, 14, 13] : [255, 255, 255]
  if (layers.length && layers[layers.length - 1][3] === 1) out = layers.pop()!.slice(0, 3) as RGB
  while (layers.length) out = composite(layers.pop()!, out)
  return out
}

const unreadable = (el: Element, e: unknown): Failure => ({ target: name(el), value: String((e as Error).message ?? e) })

function segments() {
  const f: Failure[] = []
  const sets = all('fieldset.seg')
  for (const s of sets) {
    const w = [...s.querySelectorAll('label')].map((l) => l.getBoundingClientRect().width)
    if (Math.max(...w) - Math.min(...w) > 1) f.push({ target: name(s), value: w.map((x) => x.toFixed(1)).join(' / ') })
  }
  return check('segments', f, sets.length, sets.length > 0)
}

function controls() {
  const f: Failure[] = []
  const ctl = all('.field').map((fl) => fl.lastElementChild as HTMLElement).filter(Boolean)
  const lefts = ctl.map((c) => c.getBoundingClientRect().left)
  if (lefts.length && Math.max(...lefts) - Math.min(...lefts) > 1) f.push({ target: 'left edges', value: lefts.map((x) => x.toFixed(1)).join(' / ') })
  for (const c of ctl) {
    const w = c.getBoundingClientRect().width
    if (Math.abs(w - 264) > 1) f.push({ target: name(c), value: w.toFixed(1) })
  }
  return check('controls', f, ctl.length, ctl.length > 0)
}

function nowrap() {
  const f: Failure[] = []
  const sel = '.lab, .btn, .seg label, .tag, .h3, .side a, .side button, .recent .t, .big, .meta span'
  const els = all(sel).filter(visible)
  for (const el of els) {
    const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT)
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (!n.textContent?.trim() || n.parentElement?.closest('.tip')) continue // tips may wrap
      const range = document.createRange()
      range.selectNodeContents(n)
      const rects = [...range.getClientRects()]
      if (rects.length && !oneLine(rects)) f.push({ target: name(el), value: `${rects.length} rects` })
    }
  }
  return check('nowrap', f, els.length)
}

function sizes() {
  const f: Failure[] = []
  const small = all('button, select, .seg label, label.cls').filter(visible)
  const big = all('.btn:not(.sm), select, .folder span').filter(visible)
  for (const el of small) {
    const h = el.getBoundingClientRect().height
    if (h < 30) f.push({ target: name(el), value: `${h.toFixed(1)}px < 30` })
  }
  for (const el of big) {
    const h = el.getBoundingClientRect().height
    if (h < 36) f.push({ target: name(el), value: `${h.toFixed(1)}px < 36` })
  }
  return check('sizes', f, small.length + big.length)
}

function contrastText() {
  const f: Failure[] = []
  let measured = 0
  for (const el of all('body *').filter(visible)) {
    if (el.closest(':disabled, [aria-disabled="true"], .tip:not(.open)')) continue
    if (![...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim())) continue
    measured++
    try {
      const cs = getComputedStyle(el)
      const bg = backdrop(el)
      const fg = composite(parseRGBA(cs.color), bg)
      const size = parseFloat(cs.fontSize)
      const large = size >= 24 || (size >= 18.66 && +cs.fontWeight >= 700)
      const ratio = contrast(fg, bg)
      if (ratio < (large ? 3 : 4.5)) f.push({ target: name(el), value: ratio.toFixed(2) })
    } catch (e) {
      f.push(unreadable(el, e))
    }
  }
  return check('contrast-text', f, measured)
}

function contrastEdges() {
  const f: Failure[] = []
  const els = all('select, .folder span, fieldset.seg, .btn.secondary, .info, .drop, .rest').filter(visible)
  for (const el of els) {
    try {
      // .info draws its ring on ::before so its button can be a 30px target
      const ring = el.matches('.info') ? getComputedStyle(el, '::before') : getComputedStyle(el)
      const bg = backdrop(el.parentElement)
      const ratio = parseFloat(ring.borderTopWidth) > 0 ? contrast(composite(parseRGBA(ring.borderTopColor), bg), bg) : 0
      if (ratio < 3) f.push({ target: name(el), value: ratio.toFixed(2) })
    } catch (e) {
      f.push(unreadable(el, e))
    }
  }
  return check('contrast-edges', f, els.length, els.length > 0)
}

// a hidden pane never runs animation frames, so settle on a timer too
const frame = () => new Promise<void>((r) => { requestAnimationFrame(() => r()); setTimeout(r, 50) })
const isOpen = (tip: HTMLElement) => tip.classList.contains('open') && ('showPopover' in tip ? tip.matches(':popover-open') : true)

async function tooltips() {
  const f: Failure[] = []
  let unfocused = false
  // a modal dialog makes the page behind it inert: those tips cannot be hovered or focused, so they are not measured
  const modal = document.querySelector('dialog[open]') // every dialog here opens with showModal(); :modal needs Safari 15.6
  const wraps = all<HTMLElement>('.tipw').filter((w) => visible(w) && (!modal || modal.contains(w)))
  for (const wrap of wraps) {
    const btn = wrap.querySelector<HTMLElement>('.info')!
    const tip = wrap.querySelector<HTMLElement>('.tip')
    const id = `${name(btn)} [${btn.getAttribute('aria-label')}]` // every i reads "i": the label says which one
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
      // Hoverable: a pointer crossing the gap between button and tip must stay inside .tipw, or pointerleave closes the tip.
      const b = btn.getBoundingClientRect()
      const [near, far] = r.bottom <= b.top ? [r.bottom, b.top] : [b.bottom, r.top]
      // The arrow alone bridges only 12px at the tip's centre, so sample the button's edges too (where they overlap the tip).
      const xs = [b.left + 3, b.left + b.width / 2, b.right - 3].filter((v) => v > r.left && v < r.right)
      for (const x of xs)
        for (const t of [0.1, 0.5, 0.9]) {
          const y = near + (far - near) * t
          const hit = document.elementFromPoint(x, y)
          if (!hit || !wrap.contains(hit)) f.push({ target: id, value: `gap at ${Math.round(x)},${Math.round(y)} is outside .tipw (the tip closes before it can be reached)` })
        }
    }
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    if (isOpen(tip)) f.push({ target: id, value: 'Escape did not close' })
    ;(document.activeElement as HTMLElement | null)?.blur() // focusing the focused element fires nothing
    btn.focus()
    // A document without focus (a background pane) fires no focus events; the Tab walk covers real focus.
    const focused = document.hasFocus()
    if (!focused) { btn.dispatchEvent(new FocusEvent('focus')); unfocused = true }
    await frame(); await frame() // focus may scroll the button into view; the tip must survive that
    // The window losing focus blurs the button, and the tip rightly closes: nothing was measured, so say that.
    if (focused && !document.hasFocus()) f.push({ target: id, value: 'the window lost focus during the check; run it again' })
    else if (!isOpen(tip)) f.push({ target: id, value: 'focus did not open' })
    btn.blur()
    if (!document.hasFocus()) btn.dispatchEvent(new FocusEvent('blur'))
    if (isOpen(tip)) f.push({ target: id, value: 'blur did not close' })
    wrap.dispatchEvent(new PointerEvent('pointerleave'))
  }
  return check('tooltips', f, wraps.length, wraps.length > 0, unfocused ? 'document had no focus: focus and blur were dispatched, not native' : undefined)
}

function motion() {
  let found = 0
  for (const s of document.styleSheets)
    for (const r of s.cssRules) {
      if (!(r instanceof CSSMediaRule) || !/prefers-reduced-motion:\s*reduce/.test(r.conditionText)) continue
      for (const x of r.cssRules) {
        // Chromium serialises `*::before` as `::before` and expands the shorthands, so read the longhands
        const { selectorText: sel, style } = x as CSSStyleRule
        if (/(^|,\s*)\*/.test(sel) && /::before/.test(sel) && /::after/.test(sel) && style.getPropertyValue('transition-property') === 'none' && style.getPropertyValue('animation-name') === 'none') found++
      }
    }
  return check('motion', found ? [] : [{ target: 'stylesheets', value: 'no (prefers-reduced-motion: reduce) rule with transition/animation none on *, ::before, ::after' }], found)
}

const screenName = () => document.querySelector<HTMLElement>('[data-screen]')?.dataset.screen ?? 'unknown'

function layout() {
  const f: Failure[] = []
  const d = document.documentElement
  let measured = 1
  if (d.scrollWidth > innerWidth) f.push({ target: 'page', value: `scrollWidth ${d.scrollWidth} > ${innerWidth}` })
  if (screenName() === 'review') {
    const phs = all('.ph').filter(visible)
    measured += phs.length
    // only the empty state ("No duplicates found.") may show no photos
    if (!phs.length && !document.querySelector('.queue .empty')) f.push({ target: '.ph', value: 'Review shows no image spots' })
    for (const ph of phs) {
      const w = ph.getBoundingClientRect().width
      if (w < 200) f.push({ target: name(ph), value: `${w.toFixed(0)}px < 200` })
    }
  }
  return check('layout', f, measured)
}

const engine = () => {
  const ua = navigator.userAgent
  if (/Chrome|Edg/.test(ua)) return '__TAURI_INTERNALS__' in window && !(window as any).__TAMPI_MOCK__ ? 'webview2' : 'chromium'
  return /AppleWebKit/.test(ua) ? 'webkit' : 'unknown'
}

export async function tampiEvidence(): Promise<Report> {
  const checks = [segments(), controls(), nowrap(), sizes(), contrastText(), contrastEdges(), await tooltips(), motion(), layout()]
  return {
    screen: screenName(),
    scheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
    width: innerWidth,
    height: innerHeight,
    engine: engine(),
    ok: checks.every((c) => c.pass || !c.applies),
    checks,
  }
}

/** The active element and its outline. A real Tab key moves focus; synthetic events do not. */
tampiEvidence.focused = () => {
  let el = document.activeElement as HTMLElement | null
  if (!el) return null
  // A segmented radio is clipped away: its label is what shows the ring, so that is what is measured.
  if (el.matches('.seg input')) el = el.closest('label') ?? el
  const cs = getComputedStyle(el)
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
  // the list's bottom can move while it scrolls (rows and images settling): read it every frame
  let max = q.scrollHeight - q.clientHeight
  const times: number[] = []
  const start = performance.now()
  let last = start
  while (!scrollDone(q.scrollTop, max, last - start)) {
    await frame()
    const now = performance.now()
    times.push(now - last)
    last = now
    max = q.scrollHeight - q.clientHeight
    q.scrollTop = Math.min(max, scrollTarget(now - start))
    watch() // rows can mount while scrolling
  }
  await new Promise((r) => setTimeout(r, 1200))
  io.disconnect()
  const pending = seen.size - blank.length // never decoded: count the whole wait
  return {
    frames: times.length,
    p50: percentile(times, 0.5),
    p95: percentile(times, 0.95),
    maxBlankMs: Math.max(0, ...blank, pending > 0 ? 1200 : 0),
    images: seen.size,
    scrolledPx: Math.round(q.scrollTop),
    reachedBottom: q.scrollTop >= q.scrollHeight - q.clientHeight - 1,
  }
}

/**
 * Walks Review's pages the way a user does (the pager, PageUp/PageDown, ↑/↓, the page-size radios, the sidebar) and reads where each
 * step ends. Run on `?screen=review&state=large` (587 look-alikes, 1,759 pairs). Starts and ends on Look-alikes, page 1 of 50.
 */
export async function tampiPaging() {
  const q = document.querySelector<HTMLElement>('.queue')
  if (!q) throw new Error('no .queue on this screen')
  const steps: { step: string; got: string; pass: boolean }[] = []
  const settle = async () => { await frame(); await frame() }
  const press = async (k: string, times = 1) => {
    for (let i = 0; i < times; i++) document.body.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }))
    await settle()
  }
  const side = (i: number) => all<HTMLButtonElement>('.side button')[i].click()
  const size = async (n: number) => { document.querySelector<HTMLInputElement>(`input[name=review-page-size][value="${n}"]`)!.click(); await settle() }
  const pager = (t: string) => all<HTMLButtonElement>('.pager button').find((b) => b.textContent === t)
  const page = () => document.querySelector('.pager .num')?.textContent ?? 'no pager'
  const cur = () => document.querySelector<HTMLElement>('.row.cur')
  const rowText = () => cur()?.textContent?.replace(/\s+/g, ' ').slice(0, 90) ?? 'no ring'
  const index = () => all('.row').indexOf(cur()!)
  const seen = () => {
    const c = cur()?.getBoundingClientRect(), v = q.getBoundingClientRect()
    return !!c && c.top >= v.top - 1 && c.bottom <= v.bottom + 1
  }
  const state = () => `${page()}, ${all('.row').length} rows, ring on row ${index() + 1}, ${seen() ? 'in view' : 'NOT IN VIEW'}, list at ${Math.round(q.scrollTop)}px, rest line ${document.querySelector('.rest') ? 'shown' : 'hidden'}`
  const step = (what: string, pass: boolean) => steps.push({ step: what, got: state(), pass })

  side(1); await settle(); side(0); await settle() // All pairs, then Look-alikes: page 1 whatever page it was on
  await size(50)
  step('Look-alikes opens on page 1: Previous disabled, 50 rows, ring on the first row', page().startsWith('Page 1 of') && pager('Previous')!.disabled && all('.row').length === 50 && index() === 0 && seen())
  pager('Next')!.click(); await settle()
  step('Next: page 2, ring on its first row, list at the top', page().startsWith('Page 2 of') && index() === 0 && q.scrollTop === 0 && seen())
  await press('PageUp')
  step('PageUp: back to page 1', page().startsWith('Page 1 of') && index() === 0 && seen())
  await press('ArrowDown', 49)
  step('Down 49 times: the 50th pair, still page 1, in view', page().startsWith('Page 1 of') && index() === 49 && seen())
  await press('ArrowDown')
  step('Down once more crosses to page 2: ring on its first row, list at the top', page().startsWith('Page 2 of') && index() === 0 && q.scrollTop === 0 && seen())
  await press('ArrowUp')
  step('Up crosses back: page 1, ring on the 50th row, in view', page().startsWith('Page 1 of') && index() === 49 && seen())
  for (let i = 0; i < 200 && !pager('Next')!.disabled; i++) await press('PageDown')
  const last = page()
  step('PageDown to the end: last page, Next disabled, the rest line shown', pager('Next')!.disabled && !pager('Previous')!.disabled && !!document.querySelector('.rest') && index() === 0 && seen())
  await press('PageDown')
  step('PageDown on the last page does nothing', page() === last && index() === 0)
  await press('PageUp')
  pager('Next')!.focus(); pager('Next')!.click(); await settle()
  step('Next into the last page: Next disabled, focus handed to Previous, list at the top, ring in view', pager('Next')!.disabled && document.activeElement === pager('Previous') && q.scrollTop === 0 && seen())
  await press('ArrowUp'); await press('ArrowUp')
  const pair = rowText()
  const was = page()
  await size(20)
  const at20 = page()
  step('Per page 20 keeps the same pair on screen, on its own page', rowText() === pair && seen() && at20 !== was)
  await size(100)
  step('Per page 100 keeps the same pair on screen', rowText() === pair && seen() && all('.row').length <= 100)
  await size(50)
  side(1); await settle()
  step('All pairs opens on page 1 with the ring on the first row and no rest line', page().startsWith('Page 1 of') && index() === 0 && !document.querySelector('.rest'))
  await press('PageDown'); await press('PageDown')
  side(1); await settle()
  step('Clicking the list you are on keeps its page', page().startsWith('Page 3 of'))
  side(0); await settle()
  step('Another list starts on page 1', page().startsWith('Page 1 of') && index() === 0)
  return { ok: steps.every((x) => x.pass), steps }
}

export function install() {
  Object.assign(window, { tampiEvidence, tampiScrollTest, tampiPaging })
}
