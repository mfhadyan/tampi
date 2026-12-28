import { expect, test } from 'vitest'
import { className, count, images, estimate, fileName, files, pct, shortPath, timeLeft } from './format'

test('className names the photos that are in no subfolder', () => {
  expect(className('(root)')).toBe('Not in a subfolder')
  expect(className('Blast')).toBe('Blast')
})

test('format', () => {
  expect(images(1)).toBe('1 image')
  expect(images(7715)).toBe('7,715 images')
  expect(count(7715)).toBe('7,715')
  expect(pct(0.855)).toBe('85.5%')
  expect(files(1)).toBe('1 file')
  expect(files(294)).toBe('294 files')
  expect(estimate(7715, 'fast')).toBe('about 6 min')
  expect(estimate(2000, 'fast')).toBe('about 2 min')
  expect(estimate(100, 'fast')).toBe('under 1 min')
  expect(estimate(7715, 'light')).toBe('about 6 min')
  expect(estimate(1000, 'background')).toBe('about 2 min')
  expect(timeLeft(10_000, 5, 1000)).toBeNull()
  expect(timeLeft(60_000, 100, 1000)).toBe('9 min left')
  expect(timeLeft(1_000, 990, 1000)).toBe('under 1 min left')
  expect(shortPath('D:\\a\\b\\RiceLeafDiseaseBD\\Original images')).toBe('D:\\…\\RiceLeafDiseaseBD\\Original images')
  expect(shortPath('/Users/x/data')).toBe('/Users/x/data')
  expect(shortPath('/Users/x/a/b/c')).toBe('/Users/…/b/c')
  expect(fileName('Blast/blast_773.jpg')).toBe('blast_773.jpg')
})
