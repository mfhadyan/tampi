import { expect, test } from 'vitest'
import { closeAsk, undoAsk } from './done'

test('undoAsk names the count, or the moved files after a failed move', () => {
  expect(undoAsk(1).title).toBe('Put back 1 file?')
  expect(undoAsk(1234).title).toBe('Put back 1,234 files?')
  expect(undoAsk(null).title).toBe('Put back the moved files?')
  expect(undoAsk(5)).toMatchObject({ body: 'They return to the dataset. Nothing is deleted.', confirm: 'Undo', cancel: 'Cancel' })
})

test('closeAsk asks only on Review with unapplied edits', () => {
  expect(closeAsk('review', 3)).toMatchObject({ title: 'Discard 3 changes?', confirm: 'Discard', cancel: 'Keep editing' })
  expect(closeAsk('review', 1)?.title).toBe('Discard 1 change?')
  expect(closeAsk('review', 0)).toBeNull()
  for (const s of ['home', 'setup', 'scanning', 'done']) expect(closeAsk(s, 4)).toBeNull()
})
