import { useEffect } from 'react'
import type { KitEngine } from '@kition/sdk/editor'
import { fontsAdded } from './fonts'

/** Lays the drawing's type out again when a font it needs came after it was shown (one the host lends, or a file of the package). */
export function useDrawingFonts(doc: KitEngine | null) {
  useEffect(
    () =>
      doc?.onResources(() => {
        fontsAdded()
        void doc
          .invoke<boolean>('refreshType')
          .then(() => doc.refreshInfo())
          .catch(() => undefined)
      }),
    [doc],
  )
}
