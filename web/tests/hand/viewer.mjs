// A host opens a drawing with view permission. Drive the same canvas and menus as a person.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import init, { VectorDocument } from '../../public/engine/kition_vector_kit.js'

await init({ module_or_path: await readFile(new URL('../../public/engine/kition_vector_kit_bg.wasm', import.meta.url)) })
const fixture = VectorDocument.create('Sample.kvector', 320, 240)
const make = (command, params) => JSON.parse(fixture.execute(command, JSON.stringify(params)))
const rect = make('shape.rectangle', { x: 130, y: 90, width: 60, height: 60 }).id
const title = make('text.add', { x: 30, y: 70, text: 'Visitor map' }).id
make('artboard.new', { name: 'Detail', width: 120, height: 80 })
const drawing = Buffer.from(fixture.save('Sample.kvector'))
fixture.free()

const server = await createServer({ configFile: fileURLToPath(new URL('../../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (process.argv[2] === 'webkit' ? webkit : chromium).launch()
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.route('**/sample/Sample.kvector', route => route.fulfill({ body: drawing }))
  await page.addInitScript(() => {
    // Observe the bytes Copy would write without depending on OS clipboard permissions.
    window.copies = []
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: {
      write: async ([item]) => window.copies.push(await (await item.getType('text/plain')).text()),
    } })
  })
  const url = 'http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?modes=menus&locale=en-US&presence=1'
  await page.goto(url + '&role=viewer')
  const kit = page.frameLocator('#kit')
  const byId = id => kit.getByTestId(id)
  const app = kit.locator('.kui-app[data-ready="true"]')
  const surface = byId('kit-canvas-surface')
  await app.waitFor()
  await surface.waitFor()
  const primary = await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform) ? 'Meta' : 'Control')
  const inspect = () => page.evaluate(() => window.devHost.connection().ai.inspect())
  const before = await inspect()
  const nodes = before.details.layers.flatMap(layer => layer.children)
  assert.equal(nodes.find(node => node.id === title).text, 'Visitor map')
  assert.equal(nodes.find(node => node.id === rect).bounds.width, 60)
  const files = () => page.evaluate(() => Array.from(window.devHost.files, ([name, f]) => [name, f.version]))
  const original = await files()
  const absent = async selector => assert.equal(await kit.locator(selector).count(), 0, selector)
  const dialogs = '[role="dialog"], .kui-dialog, .kui-dialog-backdrop'
  await absent(dialogs + ', .kui-toast')
  await absent('.vector-rail, .vector-proxies, [data-testid^="vector-control-"], [data-testid^="vector-dock-"], [data-testid="vector-menu-Window"], .vector-paste-catcher')
  assert.equal(await byId('vector-artboard-pick').locator('option').count(), 2)
  await byId('vector-menu-View').click()
  assert.ok(await kit.getByText('Fit Artboard in Window', { exact: true }).isVisible())
  for (const label of ['Show Bounding Box', 'Show Corner Widget', 'Smart Guides', 'Snap to Point', 'Make Guides']) {
    assert.equal(await kit.getByText(label, { exact: true }).count(), 0)
  }
  await page.keyboard.press('Escape')
  await byId('vector-menu-Help').click()
  await kit.getByRole('menuitem', { name: /Command Palette/i }).click()
  const field = byId('vector-palette-field')
  await field.fill('Delete')
  await byId('vector-palette-empty').waitFor()
  await page.keyboard.press('Escape')

  await surface.click({ button: 'right' })
  const menu = byId('vector-canvas-menu')
  await menu.waitFor()
  assert.deepEqual(await menu.getByRole('menuitem').allTextContents(), ['Select All'])
  await byId('vector-canvas-menu-edit-selectAll').click()
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect()).details.selection.length === 2)
  await surface.click({ button: 'right' })
  await menu.waitFor()
  assert.deepEqual((await menu.getByRole('menuitem').allTextContents()).map(label => label.replace(/Copy.*/, 'Copy')), ['Copy', 'Select All', 'Deselect'])
  await byId('vector-clipboard-copy').click()
  const frame = page.frames().find(frame => frame !== page.mainFrame())
  await frame.waitForFunction(() => window.copies.length === 1)
  await app.focus()
  await page.keyboard.press(primary + '+c')
  await frame.waitForFunction(() => window.copies.length === 2)
  assert.ok(await frame.evaluate(() => window.copies.every(text => text.length > 0)))
  await page.keyboard.press(primary + '+x')
  await absent('.kui-toast')
  assert.equal(await frame.evaluate(() => window.copies.length), 2)
  for (const key of ['Delete', 'Backspace', 'ArrowRight', 'Enter', 't', '+', primary + '+d', primary + '+v', primary + '+Alt+p', primary + '+Shift+n', primary + '+Alt+s', primary + '+Shift+m', primary + '+Alt+Shift+e', primary + '+s']) {
    await page.keyboard.press(key)
    await absent(dialogs)
  }
  await surface.evaluate(canvas => {
    const data = new DataTransfer()
    data.setData('text/plain', 'Pasted text')
    canvas.dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }))
    data.items.add(new File(['<svg xmlns="http://www.w3.org/2000/svg"/>'], 'drop.svg', { type: 'image/svg+xml' }))
    for (const type of ['dragover', 'drop']) canvas.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: data }))
  })
  await absent('[data-drop="true"]')

  const after = await inspect()
  assert.deepEqual(after.details.layers, before.details.layers)
  assert.deepEqual(after.details.history, before.details.history)
  assert.deepEqual(after.details.artboards, before.details.artboards)
  assert.equal(after.dirty, false)
  assert.deepEqual(await files(), original)
  assert.ok(await page.evaluate(() => window.devHost.changes.every(change => !change.dirty) && !window.devHost.hostPicks.length && !window.devHost.exportNames.length))
  await page.goto(url)
  await app.waitFor()
  await byId('vector-control-fill').waitFor()
  await byId('vector-properties-panel').waitFor()
  await surface.click({ button: 'right' })
  await byId('vector-canvas-menu-edit-paste').waitFor()
  assert.deepEqual(errors, [])
} finally {
  await browser.close()
  await server.close()
}
