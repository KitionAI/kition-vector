import { useSyncExternalStore } from 'react'

/**
 * The fonts of the editor's page. The engine asks for the files of the package a drawing's type is
 * set in, and the host lends it those installed on the computer; the page gives it a font file the
 * person chose, and shows a family of the package in its own face in the font menu.
 */

/** An engine document as the editor holds it (`session.doc`): `refreshInfo` after its type was laid out again. */
export type FontEngine = { invoke<T = unknown>(name: string, ...args: unknown[]): Promise<T>; refreshInfo?: () => Promise<unknown> }

let added = 0
const listeners = new Set<() => void>()

/** The engine has faces it did not have: what it offers may be more. */
export function fontsAdded() {
  added += 1
  for (const listener of listeners) listener()
}

/** A count that moves when the engine got faces, for what is asked of it again then. */
export function useFontsAdded(): number {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => added,
  )
}

type Face = readonly [file: string, weight: string]

/** The upright face of the package's families, for the menu. */
const PREVIEWS: Readonly<Record<string, Face>> = {
  Arimo: ['Arimo-Variable.ttf', '400 700'],
  'Bricolage Grotesque': ['BricolageGrotesque-Variable.ttf', '200 800'],
  Cousine: ['Cousine-Regular.ttf', '400'],
  Inter: ['Inter-Regular.ttf', '400'],
  'JetBrains Mono': ['JetBrainsMono-Regular.ttf', '400'],
  Lora: ['Lora-Variable.ttf', '400 700'],
  'Ma Shan Zheng': ['MaShanZheng-Regular.ttf', '400'],
  NanumGothic: ['NanumGothic-Regular.ttf', '400'],
  'Source Sans 3': ['SourceSans3-Regular.ttf', '400'],
  'Source Serif 4': ['SourceSerif4-Regular.ttf', '400'],
  Tinos: ['Tinos-Regular.ttf', '400'],
}

/** The file of the package that shows `family` in the menu, if it has one. */
export function previewFile(family: string): string | undefined {
  return Object.hasOwn(PREVIEWS, family) ? PREVIEWS[family][0] : undefined
}

const pageFaces = new Set<string>()

/** Registers a face with the page (once), so the font menu draws the family in its own face. */
function addToPage(family: string, key: string, source: string | ArrayBuffer, descriptors: FontFaceDescriptors = {}) {
  if (pageFaces.has(key) || typeof FontFace === 'undefined') return
  pageFaces.add(key)
  try {
    void new FontFace(family, source, descriptors).load().then(
      (loaded) => document.fonts.add(loaded),
      () => undefined,
    )
  } catch {
    // The page draws it in a fallback; the engine has it all the same.
  }
}

/** Shows `family` in its own face in the font menu, when the package has it (once chosen: the menu alone reads no font). */
export function showFamily(family: string) {
  const file = previewFile(family)
  if (file) addToPage(family, file, `url(${JSON.stringify(new URL(`./resources/fonts/${file}`, document.baseURI).href)})`, { weight: PREVIEWS[family][1] })
}

/**
 * A font file the person chose (Type › Load Font File…): given to the engine, which lays the
 * drawing's type out again in it, and to the page; answers its families (empty when it is not a
 * font the engine reads).
 */
export async function loadFontFile(engine: FontEngine, name: string, bytes: Uint8Array): Promise<string[]> {
  const answer = JSON.parse(await engine.invoke<string>('addFace', bytes).catch(() => '{}')) as { faces?: number; fontFamilies?: string[] }
  if ((answer.faces ?? 0) > 0) {
    // The page asks the engine for the picture anew.
    await engine.refreshInfo?.().catch(() => undefined)
    fontsAdded()
  }
  const families = answer.fontFamilies ?? []
  for (const family of families) addToPage(family, `file:${name}:${family}`, bytes.slice().buffer)
  return families
}
