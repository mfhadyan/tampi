import { expect, it } from 'vitest'
import { DINOV3, MIT, SUMMARY } from './licenses'

it('bundles both license texts and the summary', () => {
  expect(MIT).toContain('MIT License')
  expect(DINOV3).toContain('DINOv3 License')
  expect(SUMMARY).toBe("Tampi's code is under the MIT License. The bundled model is a converted copy of Meta's DINOv3 ViT-S/16 and stays under the DINOv3 License, which does not allow use for military or warfare purposes, nuclear industries or applications, espionage, or guns and illegal weapons.")
})
