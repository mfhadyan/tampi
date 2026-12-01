import { count, files } from './format'

export type Ask = { title: string; body: string; confirm: string; cancel: string }

/** The Undo question; `moved` is null after a failed move, when the count is not known. */
export const undoAsk = (moved: number | null): Ask => ({
  title: moved === null ? 'Put back the moved files?' : `Put back ${files(moved)}?`,
  body: 'They return to the dataset. Nothing is deleted.',
  confirm: 'Undo',
  cancel: 'Cancel',
})

/** Closing the window asks only on Review with unapplied edits; anywhere else it just closes. */
export const closeAsk = (screen: string, changes: number): Ask | null =>
  screen === 'review' && changes > 0
    ? { title: `Discard ${count(changes)} ${changes === 1 ? 'change' : 'changes'}?`, body: 'Your Keep both and Swap edits will be lost.', confirm: 'Discard', cancel: 'Keep editing' }
    : null
