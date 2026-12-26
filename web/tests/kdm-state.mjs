// A drawing changed outside Kition keeps its KDM state (Kit UI protocol UI-R1):
// node tests/kdm-state.mjs [chromium|webkit]. Opens dev.html with the KDM state and checkpoints kept,
// edits and saves, then gives the file new bytes from elsewhere (`devHost.reopenChanged`). The
// host hands over the stored KDM state and the engine writes the newer file's state onto it as one
// `import` change: the outside change shows, the KDM state is the same one (its id, its line of
// changes, its checkpoints), and the object ids from before stay. Undo steps live in the session,
// so they are not asserted here.
import fs from 'node:fs/promises'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { paintText } from '../src/inspected.ts'

// The outside program: the kit's own engine, loaded here as the sample script loads it.
const web = fileURLToPath(new URL('..', import.meta.url))
const engine = await import(pathToFileURL(`${web}public/engine/kition_vector_kit.js`).href)
await engine.default({ module_or_path: await fs.readFile(`${web}public/engine/kition_vector_kit_bg.wasm`) })

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const page = await (await browser.newContext({ viewport: { width: 1440, height: 900 } })).newPage()
// The editor's autosave off: this test saves with the Save button, which shows only while an edit waits.
await page.addInitScript(() => window.localStorage.setItem('kit.vector.autosave', 'off'))
const errors = []
let failures = 0
page.on('pageerror', (error) => errors.push(error.message))
const step = (name, ok, detail = '') => {
  if (!ok) failures += 1
  console.log(`${ok ? 'PASS' : 'FAIL'} ${which}: ${name}${detail ? ` - ${detail}` : ''}`)
}
const until = async (check, tries = 100) => {
  for (let i = 0; i < tries; i += 1) {
    if (await check().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const PATH = 'Sample.kvector'
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
/** Every object of the drawing, id → fill, through nested groups. */
const objects = async () => {
  const out = {}
  const walk = (nodes) => {
    for (const node of nodes ?? []) {
      out[node.id] = paintText(node.fill)
      walk(node.children)
    }
  }
  for (const layer of (await details()).layers) walk(layer.children)
  return out
}
const opened = () => page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 60000 })

try {
  await page.goto(`${origin}/dev.html?kdm-state=1&checkpoints=1`)
  await opened()
  await until(async () => (await page.evaluate(() => window.devHost.connection() != null)) && Object.keys(await objects()).length > 0)
  const rect = (await details()).layers.flatMap((layer) => layer.children).find((node) => node.live?.kind === 'rectangle')
  step('the sample has a rectangle', rect != null)

  // An edit, saved: the host keeps the file and the KDM state beside it.
  const run = await page.evaluate(async () => window.devHost.connection().ai.run([{ command: 'shape.rectangle', params: { frame: { x: 20, y: 20, width: 40, height: 40 } } }], false))
  step('edits the drawing', run.completed[0].changed)
  await page.frameLocator('#kit').getByTestId('vector-save').click()
  await until(async () => (await page.evaluate((path) => window.devHost.files.get(path).version > 1 && window.devHost.history.kdmState(path) != null, PATH)) === true)
  step('saves the file and its KDM state', await page.evaluate((path) => window.devHost.files.get(path).version > 1 && window.devHost.history.kdmState(path) != null, PATH))
  const before = await objects()
  const checkpoint = await page.evaluate(() => window.devHost.recordCheckpoint({ origin: 'save' }))
  step('the host records a checkpoint', checkpoint != null)
  const docId = await page.evaluate(async () => {
    const connection = window.devHost.connection()
    window.versionBefore = await connection.kdmState.version()
    return connection.kdmState.info()
  })
  step('the KDM state has an id', typeof docId === 'string' && docId.length > 0, String(docId))

  // Another program recolours the rectangle in the saved file: another engine, outside the page,
  // opens the file, fills the rectangle red and saves it.
  const saved = await page.evaluate((path) => Array.from(new Uint8Array(window.devHost.files.get(path).bytes)), PATH)
  const outside = engine.VectorDocument.open(PATH, Uint8Array.from(saved))
  outside.execute('paint.setFill', JSON.stringify({ ids: [rect.id], color: { rgb: '#ff0000' } }))
  const changed = outside.save()
  step('the outside program changes the file', changed != null && changed.length > 0)
  await page.evaluate((data) => window.devHost.reopenChanged(new Uint8Array(data).buffer), Array.from(changed))
  await opened()
  await until(async () => (await objects())[rect.id] === '#ff0000')
  const after = await objects()
  step('the outside change shows', after[rect.id] === '#ff0000', String(after[rect.id]))
  step('the drawing opens clean', (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).dirty === false)
  step(
    'every object keeps its id',
    JSON.stringify(Object.keys(after).sort()) === JSON.stringify(Object.keys(before).sort()),
    `${Object.keys(before)} -> ${Object.keys(after)}`,
  )
  step(
    'the other objects are unchanged',
    Object.keys(before).every((id) => Number(id) === rect.id || before[id] === after[id]),
  )
  const kept = await page.evaluate(async () => {
    const connection = window.devHost.connection()
    const { changes } = await connection.kdmState.exportChanges(window.versionBefore)
    return { docId: await connection.kdmState.info(), since: changes.byteLength }
  })
  step('the stored KDM state opened: the same KDM state id', kept.docId === docId, `${docId} -> ${kept.docId}`)
  step('its history holds the version from before, and the import after it', kept.since > 0, String(kept.since))
  step('the stored KDM state is still kept', await page.evaluate((path) => window.devHost.history.kdmState(path) != null, PATH))
  const checkpoints = await page.evaluate((path) => window.devHost.history.checkpoints(path), PATH)
  step('the checkpoint from before is kept', checkpoints.some((entry) => entry.id === checkpoint?.id))
} catch (error) {
  failures += 1
  console.log(`FAIL ${which}: ${error instanceof Error ? error.message.split('\n')[0] : String(error)}`)
} finally {
  if (errors.length) console.log(`page errors:\n${errors.slice(0, 8).join('\n')}`)
  await browser.close()
  await server.close()
}
process.exit(failures ? 1 : 0)
