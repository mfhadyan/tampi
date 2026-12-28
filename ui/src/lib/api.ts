// Mirrors src-tauri/src/{commands,session,review,dataset,recent}.rs. Every command takes snake_case argument keys.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core'

export type Sensitivity = 'strict' | 'balanced' | 'loose'
export type KeepRule = 'resolution' | 'sharpest' | 'earliest' | 'largest'
export type Mode = 'fast' | 'light' | 'background'
export type Phase = 'scan' | 'encode' | 'compare' | 'group'
export type Action = 'keep' | 'move' | 'check'

export type ClassInfo = { name: string; image_count: number }
export type Dataset = {
  root: string
  name: string
  parent: string
  classes: ClassInfo[]
  images: number
  default_dest: string | null
  thumb: string | null
}
export type Recent = {
  root: string
  name: string
  parent: string
  images: number
  classes: number
  thumb: string | null
  missing: boolean
}
export type ScanConfig = { root: string; classes: string[]; mode: Mode }
export type ScanProgress = { phase: Phase; done: number; total: number; last: string | null }
export type ScanSummary = { images: number; skipped: number }
export type ModelStatus = { path: string; found: boolean }
export type Skip = { path: string; reason: string }
export type Row = {
  group_id: number
  class: string
  action: Action
  rel_path: string
  keeper: string
  cosine: number
  hamming: number
  file_size: number
  kept_back: boolean
  src: string
  keeper_src: string
}
export type ReviewData = { root: string; dest: string; groups: number; t_hash: number; rows: Row[]; unreadable: Skip[] }
export type ApplyResult = { moved: number; skipped: Skip[]; dest: string; images_left: number; warning: string | null; error: string | null; can_undo: boolean }
export type UndoResult = { restored: number; skipped: Skip[] }

/** What the user chose on Setup; shared by Setup, Scanning, Review and Done. */
export type Settings = { classes: string[]; mode: Mode; sensitivity: Sensitivity; keep: KeepRule; dest: string }

export const model = () => invoke<ModelStatus>('model')
export const openDataset = (root: string) => invoke<Dataset>('open_dataset', { root })
export const recent = () => invoke<Recent[]>('recent')
export const forget = (root: string) => invoke<Recent[]>('forget', { root })
export const checkDest = (root: string, dest: string) => invoke<void>('check_dest', { root, dest })

export function startScan(config: ScanConfig, onProgress: (p: ScanProgress) => void) {
  const channel = new Channel<ScanProgress>()
  channel.onmessage = onProgress
  return invoke<ScanSummary>('start_scan', { config, on_progress: channel })
}
export const pauseScan = () => invoke<void>('pause_scan')
export const resumeScan = () => invoke<void>('resume_scan')
export const cancelScan = () => invoke<void>('cancel_scan')

export const review = (sensitivity: Sensitivity, keep: KeepRule, dest: string) =>
  invoke<ReviewData>('review', { sensitivity, keep, dest })
export const setStays = (relPath: string, on: boolean) => invoke<Row>('set_stays', { rel_path: relPath, on })
export const swap = (groupId: number, newKeeper: string) =>
  invoke<Row[]>('swap', { group_id: groupId, new_keeper: newKeeper })
export const apply = () => invoke<ApplyResult>('apply')
export const undo = (dest: string) => invoke<UndoResult>('undo', { dest })
/** How many files Undo would put back from `dest`. */
export const lastMove = (dest: string) => invoke<number>('last_move', { dest })
export const openPath = (path: string) => invoke<void>('open_path', { path })

export const imageUrl = (path: string) => convertFileSrc(path)
