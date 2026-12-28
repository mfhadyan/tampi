// Dev-only: answers every command with a made-up dataset so each screen can be checked in a plain browser.
// Never imported in a production build (main.ts loads it through `import.meta.env.DEV`).
import { mockConvertFileSrc, mockIPC } from '@tauri-apps/api/mocks'
import type { ApplyResult, Dataset, Recent, Row, ScanProgress, Settings } from './api'

// ?state=missing | nomodel (Home), desterr | noimages (Setup), slow | comparing | scanerr | reviewerr (Scanning),
// empty | large | applyerr | slowedit (Review): see docs/ui-evidence.md.
const state = new URLSearchParams(location.search).get('state')

const root = 'D:\\Datasets\\RiceLeafDiseaseBD\\Original images'
const names = ['Bacterial blight', 'Blast', 'Brown spot', 'Healthy', 'Rice Tungro', 'Sheath blight']
const counts = [1584, 1440, 1620, 1488, 1308, 275]

const full: Dataset = {
  root,
  name: 'Original images',
  parent: 'D:\\Datasets\\RiceLeafDiseaseBD',
  classes: names.map((name, i) => ({ name, image_count: counts[i] })),
  images: counts.reduce((a, b) => a + b, 0),
  default_dest: `${root}_duplicates`,
  thumb: null,
}

export const dataset: Dataset = state === 'noimages' ? { ...full, classes: [], images: 0 } : full

export const settings: Settings = {
  classes: dataset.classes.map((c) => c.name),
  mode: 'fast',
  sensitivity: 'balanced',
  keep: 'resolution',
  dest: dataset.default_dest!,
}

// ?state=skips: a long skipped list after the move and after an undo; ?state=warning adds a warning line.
const skips = (n: number) => Array.from({ length: n }, (_, i) => ({ path: `${names[i % 6]}/${names[i % 6]}_${2000 + i}.jpg`, reason: i % 2 ? 'the file changed since the scan' : 'a file with that name is already in the folder' }))
// ?state=failed: stopped after 3 files; ?state=failed0: stopped before any file, so there is no Undo; ?state=lastmove: Setup offers Undo; ?state=unreadable: Review lists 3 broken images.
const stopped = state === 'failed' || state === 'failed0' || state === 'applyerr'
export const result: ApplyResult = { error: stopped ? 'Could not move Blast/Blast_1000.jpg: the file is open in another program.' : null, can_undo: state !== 'failed0', moved: state === 'failed0' ? 0 : stopped ? 3 : 91, skipped: state === 'skips' ? skips(300) : [], dest: settings.dest, images_left: 7624, warning: state === 'warning' ? 'The folder is on another drive, so the move may take longer than usual.' : null }

const recents: Recent[] = state === 'missing' ? all() : all().filter((r) => !r.missing)
function all(): Recent[] { return [
  { root, name: 'Original images', parent: 'D:\\Datasets\\RiceLeafDiseaseBD', images: dataset.images, classes: 6, thumb: null, missing: false },
  { root: 'D:\\Photos\\Holiday', name: 'Holiday', parent: 'D:\\Photos', images: 412, classes: 3, thumb: null, missing: false },
  { root: 'E:\\Old\\Scans', name: 'Scans', parent: 'E:\\Old', images: 90, classes: 1, thumb: null, missing: true },
] }

// 6 look-alikes (embedding match, Hamming above t_hash) then 6 fingerprint matches (Hamming 0-4), plus 3 Check rows.
// Group 1 holds two of the Check rows, so a Swap there makes them move ("2 more in this group now move").
const spec: [string, number, number, Row['action'], number?][] = [
  ['Blast', 0.97, 22, 'move'], ['Brown spot', 0.971, 30, 'move'], ['Blast', 0.9725, 21, 'move'],
  ['Rice Tungro', 0.973, 10, 'move'], ['Rice Tungro', 0.976, 20, 'move'], ['Brown spot', 0.99, 6, 'move'],
  ['Sheath blight', 0.85, 4, 'move'], ['Rice Tungro', 0.9, 2, 'move'], ['Blast', 0.936, 3, 'move'],
  ['Brown spot', 0.95, 3, 'move'], ['Rice Tungro', 0.991, 1, 'move'], ['Healthy', 0.999, 0, 'move'],
  ['Brown spot', 0.93, 12, 'check', 1], ['Brown spot', 0.92, 9, 'check', 1], ['Bacterial blight', 0.94, 14, 'check'],
]
const row = (i: number, g: number, cls: string, cosine: number, hamming: number, action: Row['action'], keeperN = 999 + g * 7): Row => {
  const rel = `${cls}/${cls}_${1000 + i * 7}.jpg`
  const keeper = `${cls}/${cls}_${keeperN}.jpg`
  return { group_id: g, class: cls, action, rel_path: rel, keeper, cosine, hamming, file_size: 180_000 + i * 9_000, kept_back: false, src: `${root}\\${rel}`, keeper_src: `${root}\\${keeper}` }
}
// ?state=large: a first-pass-sized list (1,759 pairs, a third of them look-alikes) for the scroll test.
const big = (): Row[] => Array.from({ length: 1759 }, (_, i) => row(i, i, names[i % names.length], 0.85 + (i % 150) / 1000, i % 3 ? i % 5 : 20 + (i % 9), 'move', 5000 + i))
function rowsFresh(sensitivity = settings.sensitivity): Row[] {
  if (state === 'large') return big()
  const all = spec.map(([cls, cosine, hamming, action, g], i) => row(i, g ?? i, cls, cosine, hamming, action))
  // ?state=empty: nothing at Balanced or Strict, so Loose can be tried
  if (state === 'empty') return sensitivity === 'loose' ? all : []
  return sensitivity === 'strict' ? all.filter((r) => r.cosine >= 0.95) : all
}
let rows = rowsFresh()
const swapped = new Map<number, Row[]>() // a group's rows before its swap: a second swap restores them

const review = () => ({ root, dest: settings.dest, groups: new Set(rows.map((r) => r.group_id)).size, t_hash: 4, rows: rows.map((r) => ({ ...r })), unreadable: state === 'unreadable' ? skips(3).map((s) => ({ ...s, reason: 'not a usable image: truncated JPEG: no end-of-image marker' })) : [] })
export const reviewData = review

// ?state=slowedit: Keep both and Swap answer after 800 ms, so a Back or sensitivity change can land while one is in flight
const later = <T>(v: T) => (state === 'slowedit' ? new Promise<T>((r) => setTimeout(() => r(v), 800)) : v)

let undone = false
let paused = false
let cancelled = false

function progress(on: unknown, p: ScanProgress, index: number) {
  const id = typeof on === 'string' ? Number(on.split(':')[1]) : (on as { id: number }).id
  ;(window as any).__TAURI_INTERNALS__.runCallback(id, { index, message: p })
}

export function installMock() {
  ;(window as any).__TAMPI_MOCK__ = true // mockIPC fakes __TAURI_INTERNALS__; evidence needs to tell it from the real app
  mockConvertFileSrc('windows')
  // No photos in dev: every path resolves to a flat placeholder whose colour comes from the path.
  ;(window as any).__TAURI_INTERNALS__.convertFileSrc = (p: string) => {
    let h = 0
    for (const c of p) h = (h * 31 + c.charCodeAt(0)) % 360
    return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="84" height="84"><rect width="84" height="84" fill="hsl(${h} 45% 55%)"/></svg>`)}`
  }
  mockIPC((cmd, args: any) => {
    switch (cmd) {
      case 'model': return { path: 'models/dinov3-vits16.onnx', found: state !== 'nomodel' }
      case 'open_dataset': return dataset
      case 'recent': return recents
      case 'forget': return recents.filter((r) => r.root !== args.root)
      case 'plugin:dialog|open': return `${root}/inside` // Change on Setup: a folder inside the dataset
      case 'check_dest':
        if (state === 'desterr') throw `${args.dest} is inside ${args.root}. Choose a folder outside it.`
        return null
      case 'start_scan': {
        // ~13 s by default, ~48 s with ?state=slow; honours pause, resume and cancel like the real scan
        const total = dataset.images
        const step = state === 'slow' ? 40 : 150
        paused = cancelled = false
        if (state === 'scanerr') throw 'Could not read the model: the file is damaged.'
        return new Promise((resolve, reject) => {
          let n = 0
          const t = setInterval(() => {
            if (cancelled) { clearInterval(t); reject('cancelled'); return }
            if (paused) return
            n += step
            const i = n / step
            const cls = names[i % names.length]
            progress(args.on_progress, { phase: 'encode', done: Math.min(total, n), total, last: `${root}\\${cls}\\${cls}_${1000 + i}.jpg` }, i - 1)
            if (n >= total) { clearInterval(t); rows = rowsFresh(); resolve({ images: total, skipped: 0 }) }
          }, 250)
        })
      }
      case 'pause_scan': paused = true; return null
      case 'resume_scan': paused = false; return null
      case 'cancel_scan': cancelled = true; paused = false; return null
      case 'open_path': case 'save_evidence': return null
      case 'review':
        // ?state=comparing holds Scanning in its Comparing phase; ?state=reviewerr fails it
        if (state === 'reviewerr') throw 'Could not group the images: out of memory.'
        rows = rowsFresh(args.sensitivity)
        swapped.clear()
        return new Promise((r) => setTimeout(() => r(review()), state === 'comparing' ? 600_000 : 800))
      case 'set_stays': {
        const r = rows.find((x) => x.rel_path === args.rel_path)
        if (!r || (args.on ? r.action !== 'move' : !r.kept_back)) throw `${args.rel_path} is not a pair you can change`
        Object.assign(r, { kept_back: args.on, action: args.on ? 'check' : 'move' })
        return later({ ...r })
      }
      case 'swap': {
        // Like Rust: the chosen photo keeps, the old keeper moves, the group's Check rows now match directly and move; Keep both survives.
        const g: number = args.group_id
        const before = rows.filter((r) => r.group_id === g)
        const old = before[0].keeper
        const next = swapped.get(g) ?? before.map((r) => r.rel_path === args.new_keeper
          ? { ...r, rel_path: old, keeper: args.new_keeper, src: r.keeper_src, keeper_src: r.src, action: 'move' as const, kept_back: false }
          : { ...r, keeper: args.new_keeper, keeper_src: before.find((b) => b.rel_path === args.new_keeper)!.src, action: r.kept_back ? 'check' as const : 'move' as const })
        if (swapped.has(g)) swapped.delete(g)
        else swapped.set(g, before)
        rows = [...rows.filter((r) => r.group_id !== g), ...next]
        return later(next.map((r) => ({ ...r })))
      }
      case 'apply':
        return new Promise((r) => setTimeout(() => r(result), 600)) // long enough to see "Moving…"
      case 'last_move': return state === 'lastmove' && !undone ? 91 : 0
      case 'undo': // ~400 ms so a second click can be tried; the count is how many undos ran
        undone = true
        ;(window as any).__undoCalls = ((window as any).__undoCalls ?? 0) + 1
        return new Promise((r) => setTimeout(() => r({ restored: result.moved, skipped: state === 'skips' ? skips(120) : [] }), 400))
      default: throw new Error(`mock: no command ${cmd}`)
    }
  })
}
