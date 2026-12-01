import { expect, test } from 'vitest'
import { keyAct } from './keys'

const k = (key: string, o: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean }> = {}) =>
  ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, repeat: false, ...o })

test('Review keys map to actions', () => {
  expect(keyAct(k('ArrowUp'), 'BODY', false)).toBe('prev')
  expect(keyAct(k('ArrowDown'), 'DIV', false)).toBe('next')
  expect(keyAct(k('k'), 'BODY', false)).toBe('keep')
  expect(keyAct(k('K'), 'BODY', false)).toBe('keep') // caps lock
  expect(keyAct(k('s'), 'BUTTON', false)).toBe('swap')
  expect(keyAct(k(' '), 'BODY', false)).toBe('large')
  expect(keyAct(k('x'), 'BODY', false)).toBeNull()
  expect(keyAct(k('Enter'), 'BODY', false)).toBeNull()
})

test('Review keys are left alone in fields, dialogs and with modifiers', () => {
  for (const tag of ['INPUT', 'SELECT', 'TEXTAREA']) expect(keyAct(k('ArrowDown'), tag, false)).toBeNull()
  expect(keyAct(k('k'), 'BODY', true)).toBeNull()
  for (const m of ['ctrlKey', 'metaKey', 'altKey', 'shiftKey'] as const) expect(keyAct(k('s', { [m]: true }), 'BODY', false)).toBeNull()
  expect(keyAct(k(' '), 'BUTTON', false)).toBeNull() // a focused button keeps Space
  expect(keyAct(k('k', { repeat: true }), 'BODY', false)).toBeNull() // a held K does not toggle back and forth
  expect(keyAct(k('ArrowDown', { repeat: true }), 'BODY', false)).toBe('next')
})
