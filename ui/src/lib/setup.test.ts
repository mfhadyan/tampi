import { expect, test } from 'vitest'
import { baseName, selectedImages } from './setup'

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
