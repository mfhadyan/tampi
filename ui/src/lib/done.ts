import { count, files } from './format'

export type Ask = { title: string; body: string; confirm: string; cancel: string }

/** The Undo question; `moved` is null after a failed move, when the count is not known. */
export const undoAsk = (moved: number | null): Ask => ({
  title: moved === null ? 'Put back the moved files?' : `Put back ${files(moved)}?`,
  body: 'They return to the dataset. Nothing is deleted.',
  confirm: 'Undo',
  cancel: 'Cancel',
})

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
    ? { title: `Discard ${count(changes)} ${changes === 1 ? 'change' : 'changes'}?`, body: 'Your Keep both and Swap edits will be lost.', confirm: 'Discard', cancel: 'Keep editing' }
    : null
