import type { UndoResult } from './api'
import { count, files } from './format'

export type Ask = { title: string; body: string; confirm: string; cancel: string }

/** The Undo question. */
export const undoAsk = (moved: number): Ask => ({
  title: `Put back ${files(moved)}?`,
  body: 'They return to the dataset. Nothing is deleted.',
  confirm: 'Undo',
  cancel: 'Cancel',
})

/** What an undo from Setup did, in one line. */
export const undoneLine = ({ restored, skipped }: UndoResult) =>
  `${files(restored)} put back.${skipped.length ? ` ${count(skipped.length)} not put back: ${skipped[0].reason}.` : ''}`

export const MOVING_LINE = 'Files are being moved or put back. The window can close when that finishes.'

export type CloseStep = { kind: 'allow' } | { kind: 'busy'; line: string } | { kind: 'settle' } | { kind: 'ask'; ask: Ask }

/** What closing the window does. Moving or putting back files is never interrupted, and no "close anyway" is offered.
 *  `editing` is a Keep both or Swap still in flight: wait for it ('settle'), then decide again. */
export const closeStep = (screen: string, changes: number, moving: boolean, editing: boolean): CloseStep => {
  if (moving) return { kind: 'busy', line: MOVING_LINE }
  if (screen === 'review' && editing) return { kind: 'settle' }
  const ask = closeAsk(screen, changes)
  return ask ? { kind: 'ask', ask } : { kind: 'allow' }
}

/** Closing the window asks only on Review with unapplied edits; anywhere else it just closes. */
export const closeAsk = (screen: string, changes: number): Ask | null =>
  screen === 'review' && changes > 0
    ? { title: `Discard ${count(changes)} ${changes === 1 ? 'change' : 'changes'}?`, body: 'The choices you made on these pairs will be lost.', confirm: 'Discard', cancel: 'Keep editing' }
    : null
