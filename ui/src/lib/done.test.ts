import { expect, test } from 'vitest'
import { MOVING_LINE, closeAsk, closeStep, undoAsk, undoneLine } from './done'

test('undoAsk names the count', () => {
  expect(undoAsk(1).title).toBe('Put back 1 file?')
  expect(undoAsk(1234).title).toBe('Put back 1,234 files?')
  expect(undoAsk(5)).toMatchObject({ body: 'They return to the dataset. Nothing is deleted.', confirm: 'Undo', cancel: 'Cancel' })
})

test('undoneLine says what came back and why anything did not', () => {
  expect(undoneLine({ restored: 3, skipped: [] })).toBe('3 files put back.')
  expect(undoneLine({ restored: 1, skipped: [{ path: 'a/b.jpg', reason: 'another file has its name' }] })).toBe('1 file put back. 1 not put back: another file has its name.')
})

test('closeAsk asks only on Review with unapplied edits', () => {
  expect(closeAsk('review', 3)).toMatchObject({ title: 'Discard 3 changes?', confirm: 'Discard', cancel: 'Keep editing' })
  expect(closeAsk('review', 1)?.title).toBe('Discard 1 change?')
  expect(closeAsk('review', 0)).toBeNull()
  for (const s of ['home', 'setup', 'scanning', 'done']) expect(closeAsk(s, 4)).toBeNull()
})

test('closeStep never closes during a move or undo, and waits for an edit in flight', () => {
  for (const s of ['review', 'done']) expect(closeStep(s, 2, true, false)).toEqual({ kind: 'busy', line: MOVING_LINE })
  expect(closeStep('review', 0, true, true).kind).toBe('busy')
  expect(closeStep('review', 0, false, true)).toEqual({ kind: 'settle' })
  expect(closeStep('setup', 0, false, true)).toEqual({ kind: 'allow' })
  expect(closeStep('review', 2, false, false)).toMatchObject({ kind: 'ask', ask: { title: 'Discard 2 changes?' } })
  expect(closeStep('review', 0, false, false)).toEqual({ kind: 'allow' })
  expect(closeStep('done', 5, false, false)).toEqual({ kind: 'allow' })
})
