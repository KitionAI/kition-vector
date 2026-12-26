// The editor saves an edit by itself, and only into a file of the drawing's own, through the
// development host: node tests/autosave.mjs [chromium|webkit] (cases regressions/issue-autosave,
// regressions/issue-foreign-svg-save).
// a. a .kvector: an edit is in the file a moment later, with no Save;
// b. an SVG another program made: an edit stays in the editor and the SVG as it was; Save writes a
//    .kvector beside it and the person goes on there: the next edit saves itself into that file,
//    the SVG still as it was.
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>'
const server = await createServer({ configFile: fileURLToPath(new URL('../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await (which === 'webkit' ? webkit : chromium).launch()
const errors = []
let failure = null
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  page.on('pageerror', (error) => errors.push(error.message))
  const kit = page.frameLocator('#kit')
  const until = async (check, message) => {
    for (let n = 0; n < 200; n += 1) {
      if (await check().catch(() => false)) return
      await page.waitForTimeout(100)
    }
    assert.fail(message)
  }
  const openIn = async (name) => {
    await page.waitForFunction((file) => document.getElementById('status')?.textContent?.includes(`${file} open in `), name, { timeout: 60000 })
    await kit.locator('.kui-app[data-ready]').waitFor()
  }
  const version = (path) => page.evaluate((name) => window.devHost.files.get(name)?.version ?? 0, path)
  const text = (path) => page.evaluate((name) => new TextDecoder().decode(window.devHost.files.get(name)?.bytes ?? new ArrayBuffer(0)), path)
  const names = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details.layers.map((layer) => layer.name)
  /** The Layers panel's New Layer button: a person's edit. */
  const newLayer = async () => {
    const before = (await names()).length
    await kit.getByTestId('vector-new-layer').click()
    await until(async () => (await names()).length === before + 1, 'New Layer adds a layer')
  }

  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?modes=menus&locale=en-US`)
  await openIn('Sample.kvector')
  const opened = await version('Sample.kvector')
  await newLayer()
  await until(async () => (await version('Sample.kvector')) > opened, 'an edit to a .kvector saves itself')
  console.log(`PASS ${which} an edit to a .kvector saves itself`)

  await page.evaluate((markup) => window.devHost.open('Badge.svg', new TextEncoder().encode(markup).buffer), SVG)
  await openIn('Badge.svg')
  await newLayer()
  await page.waitForTimeout(3000)
  assert.equal(await text('Badge.svg'), SVG, 'the SVG another program made is as it was')
  assert.equal(await version('Badge.kvector'), 0, 'and no file is made until the person saves')
  await page.keyboard.press((await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta+s' : 'Control+s')
  await openIn('Badge.kvector')
  const saved = await names()
  assert.equal(saved.length, 2, 'the file Save wrote holds the edit, and the person goes on in it')
  const written = await version('Badge.kvector')
  await newLayer()
  await until(async () => (await version('Badge.kvector')) > written, 'the next edit saves itself into the .kvector')
  assert.equal(await text('Badge.svg'), SVG, 'the SVG is still as it was')
  assert.deepEqual(errors, [])
  console.log(`PASS ${which} a drawing read from an SVG goes on in the .kvector Save writes`)
} catch (error) {
  failure = error
  console.log(`FAIL ${which} ${error instanceof Error ? error.message : String(error)}${errors.length ? ` | page errors: ${errors.join(' | ')}` : ''}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failure ? 1 : 0)
