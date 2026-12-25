import { useSyncExternalStore } from 'react'

/**
 * The fonts of the editor's page. The engine asks for the files of the kit a drawing's type is set
 * in, and the host lends it those installed on the computer; the page gives it a font file the
 * person chose, and shows a family of the kit in its own face in the font menu.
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

/** The upright face of the kit's families, for the menu. */
const PREVIEWS: Readonly<Record<string, Face>> = {
  Arimo: ['fonts/arimo/Arimo-Variable.ttf', '400 700'],
  'Bricolage Grotesque': ['fonts/bricolage-grotesque/BricolageGrotesque-Variable.ttf', '200 800'],
  Cousine: ['fonts/cousine/Cousine-Regular.ttf', '400'],
  Inter: ['fonts/inter-static/Inter-Regular.ttf', '400'],
  'JetBrains Mono': ['fonts/jetbrains-mono-static/JetBrainsMono-Regular.ttf', '400'],
  Lora: ['fonts/lora/Lora-Variable.ttf', '400 700'],
  'Ma Shan Zheng': ['fonts/ma-shan-zheng/MaShanZheng-Regular.ttf', '400'],
  NanumGothic: ['fonts/nanum-gothic/NanumGothic-Regular.ttf', '400'],
  'Source Sans 3': ['fonts/source-sans-3/SourceSans3-Regular.ttf', '400'],
  'Source Serif 4': ['fonts/source-serif-4/SourceSerif4-Regular.ttf', '400'],
  Tinos: ['fonts/tinos/Tinos-Regular.ttf', '400'],
}

/** The file of the kit that shows `family` in the menu, if it has one. */
export function previewFile(family: string): string | undefined {
  return Object.hasOwn(PREVIEWS, family) ? PREVIEWS[family][0] : undefined
}

const pageFaces = new Set<string>()

/** Registers a face with the page (once), so the font menu draws the family in its own face. */
function addToPage(family: string, key: string, source: () => Promise<string | ArrayBuffer>, descriptors: FontFaceDescriptors = {}) {
  if (pageFaces.has(key) || typeof FontFace === 'undefined') return
  pageFaces.add(key)
  // Without it the page draws the family in a fallback; the engine has it all the same.
  void source()
    .then((from) => new FontFace(family, from, descriptors).load())
    .then(
      (loaded) => document.fonts.add(loaded),
      () => undefined,
    )
}

/**
 * Shows `family` in its own face in the font menu, when the kit has it (once chosen: the menu alone reads no
 * font). `address` tells where the host keeps a file of the kit.
 */
export function showFamily(family: string, address: (path: string) => Promise<string>) {
  const file = previewFile(family)
  if (file) addToPage(family, file, async () => `url(${JSON.stringify(await address(file))})`, { weight: PREVIEWS[family][1] })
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
  for (const family of families) addToPage(family, `file:${name}:${family}`, async () => bytes.slice().buffer)
  return families
}
