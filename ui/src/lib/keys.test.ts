import { expect, test } from 'vitest'
import { dropFocus, keyAct } from './keys'

const k = (key: string, o: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat: boolean }> = {}) =>
  ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, repeat: false, ...o })
/** The element the key landed on; `ring`: its focus ring shows (keyboard focus does, a mouse click does not). */
const at = (tag: string, ring = false) => ({ tag, ring })

test('Review keys map to actions', () => {
  expect(keyAct(k('ArrowUp'), at('BODY'), false)).toBe('prev')
  expect(keyAct(k('ArrowDown'), at('DIV'), false)).toBe('next')
  expect(keyAct(k('k'), at('BODY'), false)).toBe('keep')
  expect(keyAct(k('K'), at('BODY'), false)).toBe('keep') // caps lock
  expect(keyAct(k('s'), at('BUTTON', true), false)).toBe('swap')
  expect(keyAct(k(' '), at('BODY'), false)).toBe('large')
  expect(keyAct(k('PageUp'), at('BODY'), false)).toBe('pageprev')
  expect(keyAct(k('PageDown'), at('BUTTON', true), false)).toBe('pagenext')
  expect(keyAct(k('x'), at('BODY'), false)).toBeNull()
  expect(keyAct(k('Enter'), at('BODY'), false)).toBeNull()
})

test('Review keys are left alone in fields, dialogs and with modifiers', () => {
  for (const tag of ['INPUT', 'SELECT', 'TEXTAREA']) for (const key of ['ArrowDown', 'PageUp', 'PageDown']) expect(keyAct(k(key), at(tag, true), false)).toBeNull()
  for (const key of ['k', 'PageUp', 'PageDown']) expect(keyAct(k(key), at('BODY'), true)).toBeNull()
  for (const m of ['ctrlKey', 'metaKey', 'altKey', 'shiftKey'] as const) for (const key of ['s', 'PageUp', 'PageDown']) expect(keyAct(k(key, { [m]: true }), at('BODY'), false)).toBeNull()
  expect(keyAct(k('k', { repeat: true }), at('BODY'), false)).toBeNull() // a held K does not toggle back and forth
  expect(keyAct(k('ArrowDown', { repeat: true }), at('BODY'), false)).toBe('next')
  expect(keyAct(k('PageDown', { repeat: true }), at('BODY'), false)).toBe('pagenext') // a held PageDown keeps turning pages
})

test('Space presses a button only when its focus ring shows', () => {
  expect(keyAct(k(' '), at('BUTTON', true), false)).toBeNull() // keyboard focus: the browser presses the button the user sees
  expect(keyAct(k(' '), at('BUTTON', false), false)).toBe('large') // clicked, no ring: Space views the ringed pair
})

test('moving between pairs lets go of a focused button', () => {
  expect(dropFocus('next', at('BUTTON'))).toBe(true)
  expect(dropFocus('prev', at('BUTTON', true))).toBe(true)
  expect(dropFocus('next', at('BODY'))).toBe(false)
  expect(dropFocus('keep', at('BUTTON'))).toBe(false)
  expect(dropFocus('large', at('BUTTON'))).toBe(false)
})
