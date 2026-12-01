import type { ClassInfo } from './api'

/** Images in the ticked classes. */
export const selectedImages = (classes: ClassInfo[], picked: string[]) =>
  classes.reduce((n, c) => n + (picked.includes(c.name) ? c.image_count : 0), 0)

/** Last segment of a path, for the Move to field (the full path goes in its title). */
export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p
