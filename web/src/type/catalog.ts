/** The font menu's list. Pure, so `node --test` checks it without a browser. */

/** How a family shows in a font list: here (the engine sets type in it, whether its file was read yet or not), or missing (a document names it, nothing has it: drawn with a substitute). */
export type FontState = 'here' | 'missing'

/**
 * The font list: every family the engine offers, by name (case-insensitive), with the `current`
 * family kept even when nothing has it; each with its state.
 */
export function fontList(engine: readonly string[], current: string): { family: string; state: FontState }[] {
  const names = new Set(engine)
  const list = [...names].sort((a, b) => a.localeCompare(b, 'en', { sensitivity: 'base' })).map((family) => ({ family, state: 'here' as FontState }))
  return current && !names.has(current) ? [{ family: current, state: 'missing' }, ...list] : list
}

/** The recently used families after `family` was used: it first, then the others, `max` at most. */
export function withRecent(recent: readonly string[], family: string, max = 5): string[] {
  return [family, ...recent.filter((name) => name.toLowerCase() !== family.toLowerCase())].slice(0, max)
}

/** A stored list of recent families as the editor reads it, or undefined when it is not one. */
export function recentOf(raw: unknown): string[] | undefined {
  return Array.isArray(raw) && raw.every((name) => typeof name === 'string') ? (raw as string[]).slice(0, 5) : undefined
}
