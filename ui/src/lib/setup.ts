import type { ClassInfo, Dataset, KeepRule, Mode, Sensitivity, Settings } from './api'

/** One line under each setting: what the current choice does. */
export const SENSITIVITY_HELP: Record<Sensitivity, string> = {
  strict: 'Only near-identical photos. Fewest mistakes, but misses more duplicates.',
  balanced: 'Finds most duplicates with few mistakes. Start here.',
  loose: 'Finds the most duplicates, with more mistakes to check.',
}
export const KEEP_HELP: Record<KeepRule, string> = {
  resolution: 'In each group, the photo with the most pixels stays.',
  sharpest: 'In each group, the sharpest photo stays.',
  earliest: 'In each group, the photo with the earliest date stays.',
  largest: 'In each group, the biggest file stays.',
}
export const MODE_HELP: Record<Mode, string> = {
  fast: 'Uses every core. Other apps may feel slow.',
  light: 'Uses half the cores and about half the memory.',
  background: 'Uses one core, so you can keep working. Takes about twice as long.',
}

/** Images in the ticked classes. */
export const selectedImages = (classes: ClassInfo[], picked: string[]) =>
  classes.reduce((n, c) => n + (picked.includes(c.name) ? c.image_count : 0), 0)

/** Last segment of a path, for the Move to field (the full path goes in its title). */
export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p

/** Scan again re-reads the same folder: the counts are new, the settings stay. Classes that are gone drop out; if none are left, all are ticked. */
export const keepFor = (s: Settings, d: Dataset): Settings => {
  const left = s.classes.filter((c) => d.classes.some((x) => x.name === c))
  return { ...s, classes: left.length ? left : d.classes.map((c) => c.name) }
}

/** A newly opened dataset resets what depended on the old one (classes, destination); sensitivity, keep and mode stay. */
export const resetFor = (s: Settings, d: Dataset): Settings => ({ ...s, classes: d.classes.map((c) => c.name), dest: d.default_dest ?? '' })
