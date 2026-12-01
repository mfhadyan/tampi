// Dev-only: answers every command with a made-up dataset so each screen can be checked in a plain browser.
// Never imported in a production build (main.ts loads it through `import.meta.env.DEV`).
import { mockConvertFileSrc, mockIPC } from '@tauri-apps/api/mocks'
import type { ApplyResult, Dataset, Recent, Row, ScanProgress, Settings } from './api'

// ?state=missing | nomodel (Home), desterr | noimages (Setup): see docs/ui-evidence.md.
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

export const result: ApplyResult = { moved: 91, skipped: [], dest: settings.dest, images_left: 7624, warning: null }

const recents: Recent[] = state === 'missing' ? all() : all().filter((r) => !r.missing)
function all(): Recent[] { return [
  { root, name: 'Original images', parent: 'D:\\Datasets\\RiceLeafDiseaseBD', images: dataset.images, classes: 6, thumb: null, missing: false },
  { root: 'D:\\Photos\\Holiday', name: 'Holiday', parent: 'D:\\Photos', images: 412, classes: 3, thumb: null, missing: false },
  { root: 'E:\\Old\\Scans', name: 'Scans', parent: 'E:\\Old', images: 90, classes: 1, thumb: null, missing: true },
] }

// 6 look-alikes (embedding match, Hamming above t_hash) then 6 fingerprint matches (Hamming 0-4), plus 3 Check rows.
const spec: [string, number, number, Row['action']][] = [
  ['Blast', 0.97, 22, 'move'], ['Brown spot', 0.971, 30, 'move'], ['Blast', 0.9725, 21, 'move'],
  ['Rice Tungro', 0.973, 10, 'move'], ['Rice Tungro', 0.976, 20, 'move'], ['Brown spot', 0.99, 6, 'move'],
  ['Sheath blight', 0.85, 4, 'move'], ['Rice Tungro', 0.9, 2, 'move'], ['Blast', 0.936, 3, 'move'],
  ['Brown spot', 0.95, 3, 'move'], ['Rice Tungro', 0.991, 1, 'move'], ['Healthy', 0.999, 0, 'move'],
  ['Healthy', 0.93, 12, 'check'], ['Blast', 0.92, 9, 'check'], ['Bacterial blight', 0.94, 14, 'check'],
]
const rowsFresh = (): Row[] =>
  spec.map(([cls, cosine, hamming, action], i) => {
    const rel = `${cls}/${cls}_${1000 + i * 7}.jpg`
    const keeper = `${cls}/${cls}_${999 + i * 7}.jpg`
    return { group_id: i, class: cls, action, rel_path: rel, keeper, cosine, hamming, file_size: 180_000 + i * 9_000, kept_back: false, src: '', keeper_src: '' }
  })
let rows = rowsFresh()

const review = () => ({ root, dest: settings.dest, groups: rows.length, t_hash: 4, rows })

function progress(on: unknown, p: ScanProgress, index: number) {
  const id = typeof on === 'string' ? Number(on.split(':')[1]) : (on as { id: number }).id
  ;(window as any).__TAURI_INTERNALS__.runCallback(id, { index, message: p })
}

export function installMock() {
  ;(window as any).__TAMPI_MOCK__ = true // mockIPC fakes __TAURI_INTERNALS__; evidence needs to tell it from the real app
  mockConvertFileSrc('windows')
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
        const total = dataset.images
        return new Promise((resolve) => {
          let i = 0
          const t = setInterval(() => {
            const phase = i < 8 ? 'encode' : 'compare'
            progress(args.on_progress, { phase, done: Math.min(total, ++i * 600), total, last: '' }, i - 1)
            if (i >= 8) { clearInterval(t); rows = rowsFresh(); resolve({ images: total, skipped: 0 }) }
          }, 250)
        })
      }
      case 'pause_scan': case 'resume_scan': case 'cancel_scan': case 'open_path': case 'save_evidence': return null
      case 'review': return review()
      case 'set_stays': {
        const r = rows.find((x) => x.rel_path === args.rel_path)!
        r.kept_back = args.on
        return { ...r }
      }
      case 'swap': {
        rows = rows.map((r) => (r.group_id === args.group_id ? { ...r, rel_path: args.new_keeper, keeper: r.rel_path } : r))
        return rows.filter((r) => r.group_id === args.group_id)
      }
      case 'apply': return result
      case 'undo': return { restored: result.moved, skipped: [] }
      default: throw new Error(`mock: no command ${cmd}`)
    }
  })
}
