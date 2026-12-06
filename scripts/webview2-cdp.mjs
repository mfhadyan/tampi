// WARNING: while the debug port is open, any process on this computer can drive the app through it (Move and Undo included).
// Close the app when you are done and run `Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`; the variable outlives the app in that PowerShell session.
// Dev only: drives the real WebView2 window of `npm run tauri dev` (or `-- --release`) through the Chrome DevTools
// Protocol, for the evidence in docs/ui-evidence.md. Start the app with the debugging port open:
//   $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9223'; npm run tauri dev
// then run a script body against the page (Node 24: built-in fetch and WebSocket):
//   node scripts/webview2-cdp.mjs [--port 9223] -e "return await cdp.eval('location.href')"
//   node scripts/webview2-cdp.mjs [--port 9223] steps.js     (a file holding such a body; easier to quote)
// The body sees `cdp`: eval(expr), key(name, mods), click(selector, text?), view(scheme, w, h),
// evidence() (tampiEvidence in light and dark at 1440x900 and 1024x700), send(method, params), wait(ms).
// Overrides set by view() end when the script disconnects. If the window lacks the system focus, a body can call
// send('Emulation.setFocusEmulationEnabled', { enabled: true }) so focus events stay native.
// Run one client at a time: two clients running tampiEvidence() together interleave their checks and fail them.
import { readFile } from 'node:fs/promises'

const args = process.argv.slice(2)
const port = args[0] === '--port' ? args.splice(0, 2)[1] : '9223'
if (!args.length || args[0] === '-h' || args[0] === '--help') {
  console.error('usage: node scripts/webview2-cdp.mjs [--port 9223] (-e "<script body>" | <file>)\nThe app must be running with WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>.')
  process.exit(2)
}
const body = args[0] === '-e' ? args[1] : await readFile(args[0], 'utf8')

const page = (await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(5000) })).json()).find((t) => t.type === 'page')
if (!page) throw new Error(`no page target on port ${port}`)
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((ok, fail) => {
  const t = setTimeout(() => fail(new Error(`no answer from the page on port ${port} after 5 s`)), 5000)
  ws.onopen = () => (clearTimeout(t), ok())
  ws.onerror = fail
})
let id = 0
const pending = new Map()
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data)
  const p = pending.get(msg.id)
  if (!p) return
  pending.delete(msg.id)
  msg.error ? p.fail(new Error(`${p.method}: ${msg.error.message}`)) : p.ok(msg.result)
}

// key name -> [code, Windows virtual key, text]; a letter key is its lower-case letter
const KEYS = { Tab: ['Tab', 9], Enter: ['Enter', 13, '\r'], Escape: ['Escape', 27], ' ': ['Space', 32, ' '], ArrowUp: ['ArrowUp', 38], ArrowDown: ['ArrowDown', 40], PageUp: ['PageUp', 33], PageDown: ['PageDown', 34], ArrowLeft: ['ArrowLeft', 37], ArrowRight: ['ArrowRight', 39] }
const MODS = { alt: 1, ctrl: 2, meta: 4, shift: 8 }

const cdp = {
  send: (method, params = {}) => new Promise((ok, fail) => { pending.set(++id, { ok, fail, method }); ws.send(JSON.stringify({ id, method, params })) }),
  wait: (ms) => new Promise((r) => setTimeout(r, ms)),
  async eval(expression) {
    const r = await cdp.send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true })
    const x = r.exceptionDetails
    if (x) throw new Error(x.exception?.description ?? (x.exception && 'value' in x.exception ? String(x.exception.value) : x.text)) // invoke rejects with a plain string
    return r.result.value
  },
  /** A trusted key press. `mods` is e.g. 'shift' or 'ctrl+shift'. */
  async key(name, mods = '') {
    const letter = /^[a-z]$/i.test(name)
    const [code, vk, text] = letter ? [`Key${name.toUpperCase()}`, name.toUpperCase().charCodeAt(0), name] : KEYS[name] ?? []
    if (!code) throw new Error(`unknown key ${name}`)
    const modifiers = mods.split('+').filter(Boolean).reduce((m, k) => m | MODS[k], 0)
    const typed = text && !(modifiers & (MODS.ctrl | MODS.alt | MODS.meta))
    const key = letter && modifiers & MODS.shift ? name.toUpperCase() : name
    const common = { key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers }
    await cdp.send('Input.dispatchKeyEvent', { type: typed ? 'keyDown' : 'rawKeyDown', ...common, ...(typed ? { text, unmodifiedText: text } : {}) })
    await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', ...common })
    await cdp.wait(60)
  },
  /** A trusted click at the centre of the first visible `selector` (whose text includes `text`), or at [x, y]. */
  async click(selector, text) {
    let at = selector
    if (!Array.isArray(selector)) {
      at = await cdp.eval(`(() => {
        const el = [...document.querySelectorAll(${JSON.stringify(selector)})].find((e) => e.getClientRects().length && (${JSON.stringify(text ?? '')} === '' || e.textContent.includes(${JSON.stringify(text ?? '')})))
        if (!el) return null
        const r0 = el.getBoundingClientRect()
        if (r0.top < 0 || r0.bottom > innerHeight) el.scrollIntoView({ block: 'center' })
        const r = el.getBoundingClientRect()
        return [r.left + r.width / 2, r.top + r.height / 2]
      })()`)
      if (!at) throw new Error(`nothing to click: ${selector} ${text ?? ''}`)
    }
    const [x, y] = at
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y })
    await cdp.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 })
    await cdp.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 })
    await cdp.wait(100)
  },
  /** prefers-color-scheme and the viewport size, kept until the script ends. */
  async view(scheme, width, height) {
    await cdp.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] })
    await cdp.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 0, mobile: false })
    await cdp.wait(300)
  },
  /** tampiEvidence() in the four runs; each report as the page returns it. */
  async evidence() {
    const out = []
    for (const [w, h] of [[1440, 900], [1024, 700]])
      for (const s of ['light', 'dark']) {
        await cdp.view(s, w, h)
        out.push(await cdp.eval('tampiEvidence()'))
      }
    return out
  },
}

try {
  const out = await new (Object.getPrototypeOf(async () => {}).constructor)('cdp', body)(cdp)
  if (out !== undefined) console.log(JSON.stringify(out, null, 1))
} finally {
  ws.close()
}
