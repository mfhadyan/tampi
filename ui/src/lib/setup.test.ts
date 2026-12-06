import { expect, test } from 'vitest'
import type { Dataset, Settings } from './api'
import { baseName, keepFor, resetFor, selectedImages } from './setup'

const classes = [{ name: 'A', image_count: 10 }, { name: 'B', image_count: 5 }]

test('selectedImages counts only ticked classes', () => {
  expect(selectedImages(classes, ['A', 'B'])).toBe(15)
  expect(selectedImages(classes, ['B', 'gone'])).toBe(5)
  expect(selectedImages(classes, [])).toBe(0)
})

test('baseName', () => {
  expect(baseName('D:\\x\\Original images_duplicates')).toBe('Original images_duplicates')
  expect(baseName('/x/y/')).toBe('y')
})

test('resetFor resets classes and dest, keeps the choices', () => {
  const s: Settings = { classes: ['old'], sensitivity: 'strict', keep: 'sharpest', mode: 'background', dest: 'D:/old' }
  const d = { classes, default_dest: 'D:/new' } as Dataset
  expect(resetFor(s, d)).toEqual({ classes: ['A', 'B'], sensitivity: 'strict', keep: 'sharpest', mode: 'background', dest: 'D:/new' })
  expect(resetFor(s, { ...d, default_dest: null }).dest).toBe('')
})

test('keepFor keeps the settings and the classes that still exist', () => {
  const s: Settings = { classes: ['B', 'gone'], sensitivity: 'strict', keep: 'sharpest', mode: 'background', dest: 'D:/mine' }
  const d = { classes, default_dest: 'D:/other' } as Dataset
  expect(keepFor(s, d)).toEqual({ classes: ['B'], sensitivity: 'strict', keep: 'sharpest', mode: 'background', dest: 'D:/mine' })
  expect(keepFor({ ...s, classes: ['gone'] }, d).classes).toEqual(['A', 'B']) // none left: all
  expect(keepFor({ ...s, classes: [] }, d).classes).toEqual(['A', 'B'])
})
