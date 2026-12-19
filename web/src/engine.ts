import type { KitModuleManifest } from '@kition/sdk/editor'
import kit from '../../kit.json'

/** The commands that write only comment threads (kit.json `collaboration.comments.commands`). */
export const COMMENT_COMMANDS = ['comment.add', 'comment.reply', 'comment.edit', 'comment.resolve', 'comment.move', 'comment.delete'] as const

/**
 * The engine, from this package's own folder. The web build embeds no CJK face: the Chinese one
 * (`fonts/`, copied from kition-fonts by `scripts/build-engine.sh`) is given to the engine once its
 * text wants a face it does not have (`lazyFonts`, the engine's `wantsFonts`), so drawings without
 * Chinese never load it. Without it Chinese draws as missing-glyph boxes.
 *
 * `readOnly` (the host opened the drawing read-only, a viewer's session): the engine is told so
 * when the document opens (`setReadOnly`), so what a viewer runs leaves the drawing as it was:
 * Export for Screens exports without remembering its settings (exporting is a read).
 */
export function engineManifest(readOnly = false): KitModuleManifest {
  return {
    kitId: 'kit.vector',
    base: new URL('./engine/', document.baseURI).href,
    module: 'kition_vector_kit',
    documentClass: 'VectorDocument',
    lazyFonts: [new URL('./fonts/droid-sans-fallback/DroidSansFallbackFull.ttf', document.baseURI).href],
    // A person who may only comment runs these on a read-only drawing; they are kition-sdk's shared
    // comment commands (kit.json `collaboration.comments`), naming a comment by its `comment:…` id.
    commentCommands: COMMENT_COMMANDS,
    sharedComments: true,
    // The editor reads from kit.json `collaboration.comments.home` that the comments part is the
    // home of an SVG's comments.
    collaboration: kit.collaboration,
    ...(readOnly ? { setup: [{ method: 'setReadOnly', args: [true] }] } : {}),
  }
}
