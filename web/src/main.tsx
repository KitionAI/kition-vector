import { createRoot } from 'react-dom/client'
import { connectHost, createKitStrings, loadPhrases, withPhrases } from '@kition/sdk/editor'
import '@kition/sdk/editor/styles.css'
import './app.css'
import { App } from './App'
import { CATALOGS, PHRASES } from './strings'
import manifest from '../../kit.json'
import './commandIcons'

const root = createRoot(document.getElementById('root')!)

// Opened outside a host, the page says where it belongs instead of waiting forever.
const alone = window.setTimeout(() => {
  const t = createKitStrings(CATALOGS, navigator.language)
  root.render(<div className="kui-alone">{t('noHost')}</div>)
}, 3000)

// The translation catalogs of the English labels and command titles, and this editor's own.
const UPSTREAM = import.meta.glob('./i18n/upstream/*.tsv', { query: '?raw', import: 'default' })

// The kit as the host meets it; `agent` (kit.json's) has the editor refuse an agent's step in a
// form it keeps for the person (`command#param` of `agent.editorOnly`).
const kit = { id: manifest.id, version: manifest.version, capabilities: ['ai', 'kdm-state', 'lease', 'presence', 'history-authors'], brand: manifest.ui.brand, display: manifest.ui.display, exports: manifest.exports, exportData: manifest.agent.export.data, agent: manifest.agent }

void connectHost(kit).then(async (host) => {
  window.clearTimeout(alone)
  const phrases = withPhrases(await loadPhrases(UPSTREAM, host.init.locale), PHRASES, host.init.locale)
  // A title the catalogs have only without its "…" ("Rasterize…") keeps the mark after its translation.
  const phrase = (english: string) => {
    const found = phrases(english)
    if (found !== english || !english.endsWith('…')) return found
    const bare = english.slice(0, -1)
    const translated = phrases(bare)
    return translated === bare ? english : `${translated}…`
  }
  // No StrictMode: its doubled effects would open the document twice, in two engine workers.
  root.render(<App host={host} phrase={phrase} />)
})
