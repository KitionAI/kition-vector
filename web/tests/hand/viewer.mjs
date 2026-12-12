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
make('artboard.new', { name: 'Detail', frame: { width: 120, height: 80 } })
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
  const absent = async selector => assert.equal(await kit.locator(selector).count(), 0, selector)
  const dialogs = '[role="dialog"], .kui-dialog, .kui-dialog-backdrop'
  await absent(dialogs + ', .kui-toast')
  const primary = await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform) ? 'Meta' : 'Control')
  const inspect = () => page.evaluate(() => window.devHost.connection().ai.inspect({ origin: 'system' }))
  const query = (command, params = {}) => page.evaluate(async ([command, params]) => {
    const answer = await window.devHost.connection().ai.run([{ command, params }], false, { origin: 'system' })
    return answer.completed[0].result
  }, [command, params])
  const originalDocument = await query('file.json')
  assert.ok(originalDocument && originalDocument.layers)
  const before = await inspect()
  const nodes = before.details.layers.flatMap(layer => layer.children)
  assert.equal(nodes.find(node => node.id === title).text, 'Visitor map')
  assert.equal(nodes.find(node => node.id === rect).frame.width, 60)
  const files = () => page.evaluate(() => Array.from(window.devHost.files, ([name, f]) => [name, f.version]))
  const original = await files()
  await absent('.vector-rail, .vector-proxies, [data-testid^="vector-control-"], [data-testid^="vector-dock-"], [data-testid="vector-menu-Window"], .vector-paste-catcher')
  assert.equal(await byId('vector-artboard-pick').locator('option').count(), 2)
  await byId('vector-menu-View').click()
  assert.ok(await kit.getByText('Fit Artboard in Window', { exact: true }).isVisible())
  for (const label of ['Show Bounding Box', 'Show Corner Widget', 'Smart Guides', 'Snap to Point', 'Make Guides']) {
    assert.equal(await kit.getByText(label, { exact: true }).count(), 0)
  }
  await page.keyboard.press('Escape')
  await byId('vector-menu-Help').click()
  await byId('vector-control-help.palette').click()
  const field = byId('vector-palette-field')
  await field.fill('Delete')
  await byId('vector-palette-empty').waitFor()
  await page.keyboard.press('Escape')

  await surface.click({ button: 'right' })
  const menu = byId('vector-canvas-menu')
  await menu.waitFor()
  assert.deepEqual(await menu.getByRole('menuitem').allTextContents(), ['Select All'])
  await byId('vector-canvas-menu-edit-selectAll').click()
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.length === 2)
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
  // The host advertises AI in the viewer. Reads return the artwork and writes are refused.
  const found = await query('file.find', { text: 'Visitor map' })
  assert.equal(found.total, 1)
  assert.equal(found.matches[0].id, title)
  const refused = await page.evaluate(async () => {
    const connection = window.devHost.connection()
    const edit = [{ command: 'edit.delete', params: {} }]
    const reasons = []
    for (const call of [
      () => connection.ai.run(edit, false),
      () => connection.ai.run(edit, false, { draft: true }),
      () => connection.model.batch({ ops: [{ op: 'command', id: 'edit.delete', params: {} }] }),
    ]) {
      try { await call(); reasons.push(null) }
      catch (error) { reasons.push(error.data?.reason ?? error.data?.code ?? error.message) }
    }
    return reasons
  })
  for (const reason of refused) assert.match(reason, /read.only/i)

  await app.focus()
  await page.keyboard.press(primary + '+a')
  assert.equal((await inspect()).details.selection.length, 2)
  await page.keyboard.press('Escape')
  await page.waitForFunction(async () => !(await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection.length)
  const picker = byId('vector-artboard-pick')
  await byId('vector-artboard-next').click()
  assert.equal(await picker.inputValue(), '1')
  await byId('vector-artboard-previous').click()
  assert.equal(await picker.inputValue(), '0')
  await page.waitForFunction(() => window.devHost.presences.at(-1)?.viewport?.zoom > 0)
  const viewport = () => page.evaluate(() => window.devHost.presences.at(-1).viewport)
  await app.focus()
  await page.keyboard.press(primary + '+1')
  await page.waitForFunction(() => window.devHost.presences.at(-1).viewport.zoom === 1)
  const zoom = (await viewport()).zoom
  await byId('vector-zoom-in').click()
  await page.waitForFunction(z => window.devHost.presences.at(-1)?.viewport?.zoom > z, zoom)

  const point = async (x, y) => {
    const v = await viewport(), box = await surface.boundingBox()
    const [ox, oy] = before.details.origin
    return { x: box.x + (x - ox - v.x) * v.zoom, y: box.y + (y - oy - v.y) * v.zoom }
  }
  const drag = async (p, dx, dy) => {
    await page.mouse.move(p.x, p.y)
    await page.mouse.down()
    await page.mouse.move(p.x + dx, p.y + dy, { steps: 8 })
    await page.mouse.up()
  }
  // The selected rectangle gets a plain DOM outline. Engine anchor and resize handles
  // would change the raster canvas around the rectangle.
  const selectionPixels = async p => {
    const box = await surface.boundingBox()
    return surface.evaluate((canvas, { x, y }) => {
      const dpr = canvas.width / canvas.clientWidth
      const ctx = canvas.getContext('2d')
      return Array.from(ctx.getImageData(Math.round(x * dpr) - 6, Math.round(y * dpr) - 6, 12, 12).data)
    }, { x: p.x - box.x, y: p.y - box.y })
  }
  const corner = await point(130, 90)
  const pixels = await selectionPixels(corner)
  let at = await point(160, 120)
  await page.mouse.click(at.x, at.y)
  await page.waitForFunction(async id => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection[0] === id, rect)
  assert.equal(await byId('vector-selection-size').isVisible(), true)
  assert.deepEqual(await selectionPixels(corner), pixels)
  const oldX = (await viewport()).x
  await drag(at, 45, 10)
  await page.waitForFunction(x => window.devHost.presences.at(-1).viewport.x !== x, oldX)
  assert.deepEqual((await inspect()).details.layers, before.details.layers)
  const textBox = nodes.find(n => n.id === title).frame
  at = await point(textBox.x + textBox.width / 2, textBox.y + textBox.height / 2)
  await page.mouse.dblclick(at.x, at.y)
  await page.waitForFunction(async id => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.selection[0] === id, title)
  await page.keyboard.type('private edit')
  assert.equal((await inspect()).details.typing.editing, null)
  assert.equal(await byId('vector-status').textContent(), 'Visitor map')
  await absent('textarea.kui-text-sink, [contenteditable="true"]')

  const tool = byId('vector-viewer-tool')
  assert.deepEqual(await tool.locator('option').evaluateAll(rows => rows.map(o => o.value)), ['selection', 'hand', 'zoom', 'measure'])
  await tool.selectOption('measure')
  at = await point(160, 120)
  const scale = (await viewport()).zoom
  await drag(at, 24 * scale, 0)
  const reading = await byId('vector-status').textContent()
  const distance = /^D: ([\d.]+) px/.exec(reading)
  assert.ok(distance && Math.abs(Number(distance[1]) - 24) < 1, reading)
  await tool.selectOption('hand')
  const handX = (await viewport()).x
  await drag(at, -25, -10)
  await page.waitForFunction(x => window.devHost.presences.at(-1).viewport.x !== x, handX)
  await tool.selectOption('zoom')
  await page.mouse.click(at.x, at.y)
  await page.waitForFunction(z => window.devHost.presences.at(-1).viewport.zoom > z, scale)
  await tool.selectOption('selection')
  await app.focus()
  await page.keyboard.press(primary + '+y')
  await page.waitForFunction(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details.view.outline)
  await page.keyboard.press(primary + '+r')
  const ruler = byId('vector-ruler-x')
  await ruler.waitFor()
  const top = await ruler.boundingBox()
  await drag({ x: top.x + top.width / 2, y: top.y + top.height / 2 }, 0, 80)
  assert.deepEqual(await query('guide.list'), [])
  assert.deepEqual(await query('file.json'), originalDocument)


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
