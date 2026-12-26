// The editor saves an edit by itself, and only into a file of the drawing's own, through the
// development host: node tests/autosave.mjs [chromium|webkit] [own|foreign|misnamed|unused]
// own (cases regressions/issue-autosave): in a .kvector an edit is in the file a moment later, with
//   no Save; not in another format's file named .kvector, nor while a pattern is edited, until Done;
// foreign (regressions/issue-foreign-svg-save): an edit to an SVG another program made stays in the
//   editor and the SVG as it was; Save writes a .kvector beside it, says its name and offers to open
//   it, and the person stays where they are, with their undo steps;
// misnamed (regressions/issue-wrong-name-save): Save on another format's file named .kvector writes a
//   new one beside it;
// unused (regressions/issue-editing-data-unused-told): an SVG Kition Vector saved and another program
//   changed since opens as the art it shows, and says so.
import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'

const which = process.argv[2] ?? 'chromium'
const only = process.argv[3]
const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect x="10" y="10" width="80" height="60" fill="#1e3a5f"/></svg>'
// Editing data whose hash is not the markup's, as after another program's change.
const CHANGED = SVG.replace('<rect', '<metadata><kv:document xmlns:kv="urn:kition-vector:editing" hash="0">AAAA</kv:document></metadata><rect')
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
  const open = async (name, content) => {
    await page.evaluate(([file, markup]) => window.devHost.open(file, new TextEncoder().encode(markup).buffer), [name, content])
    await openIn(name)
  }
  const version = (path) => page.evaluate((name) => window.devHost.files.get(name)?.version ?? 0, path)
  const text = (path) => page.evaluate((name) => new TextDecoder().decode(window.devHost.files.get(name)?.bytes ?? new ArrayBuffer(0)), path)
  const names = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details.layers.map((layer) => layer.name)
  const primary = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
  /** The Layers panel's New Layer button: a person's edit. */
  const newLayer = async () => {
    const before = (await names()).length
    await kit.getByTestId('vector-new-layer').click()
    await until(async () => (await names()).length === before + 1, 'New Layer adds a layer')
  }
  const notice = (words) => kit.locator('.kui-toast', { hasText: words })
  const part = async (name, check, said) => {
    if (only && only !== name) return
    await check()
    console.log(`PASS ${which} ${said}`)
  }

  await page.goto(`http://127.0.0.1:${server.httpServer.address().port}/dev.html?modes=menus&locale=en-US`)
  await openIn('Sample.kvector')

  await part('own', async () => {
    const opened = await version('Sample.kvector')
    await newLayer()
    await until(async () => (await version('Sample.kvector')) > opened, 'an edit to a .kvector saves itself')
    await open('Wrong.kvector', SVG)
    await newLayer()
    await page.waitForTimeout(3000)
    assert.equal(await text('Wrong.kvector'), SVG, 'an SVG somebody named .kvector is not a file of the drawing\'s own')
  }, 'an edit saves itself into a .kvector, and not into another format\'s file of that name')

  await part('foreign', async () => {
    await open('Badge.svg', SVG)
    await newLayer()
    await page.waitForTimeout(3000)
    assert.equal(await text('Badge.svg'), SVG, 'the SVG another program made is as it was')
    assert.equal(await version('Badge.kvector'), 0, 'and no file is made until the person saves')
    await page.keyboard.press(`${primary}+s`)
    await until(async () => (await version('Badge.kvector')) > 0, 'Save writes a .kvector beside it')
    await notice('Saved as Badge.kvector').waitFor()
    // The person stays in the drawing, with their undo steps.
    await page.waitForTimeout(1000)
    assert.deepEqual(await page.evaluate(() => window.devHost.opens), [], 'the editor opens no other file by itself')
    assert.equal((await names()).length, 2)
    await kit.locator('.kui-app').focus()
    await page.keyboard.press(`${primary}+z`)
    await until(async () => (await names()).length === 1, 'the step made before the save is undone')
    // The notice opens the file, which holds the drawing as it was saved and takes the next edit.
    await notice('Saved as Badge.kvector').getByRole('button', { name: 'Open' }).click()
    await openIn('Badge.kvector')
    assert.equal((await names()).length, 2, 'the file Save wrote holds the edit')
    const written = await version('Badge.kvector')
    await newLayer()
    await until(async () => (await version('Badge.kvector')) > written, 'an edit there saves itself')
    assert.equal(await text('Badge.svg'), SVG, 'the SVG is still as it was')
  }, 'Save on an SVG another program made writes a .kvector beside it and the person stays')

  await part('misnamed', async () => {
    await open('Misnamed.kvector', SVG)
    await newLayer()
    await page.keyboard.press(`${primary}+s`)
    await until(async () => (await version('Misnamed 2.kvector')) > 0, 'Save writes a new .kvector')
    await notice('Saved as Misnamed 2.kvector').waitFor()
    assert.equal(await text('Misnamed.kvector'), SVG, 'the SVG somebody named .kvector is as it was')
    await notice('Saved as Misnamed 2.kvector').getByRole('button', { name: 'Open' }).click()
    await openIn('Misnamed 2.kvector')
    assert.equal((await names()).length, 2, 'the new file holds the edit')
    assert.equal(await text('Misnamed.kvector'), SVG)
  }, 'Save on a file of another format named .kvector writes a new one beside it')

  await part('unused', async () => {
    await open('Changed.svg', CHANGED)
    await notice('Opened as plain artwork').waitFor()
    await newLayer()
    await page.waitForTimeout(3000)
    assert.equal(await text('Changed.svg'), CHANGED, 'and nothing is written over it')
  }, 'an SVG whose editing data was not used says so')

  assert.deepEqual(errors, [])
} catch (error) {
  failure = error
  console.log(`FAIL ${which} ${error instanceof Error ? error.message : String(error)}${errors.length ? ` | page errors: ${errors.join(' | ')}` : ''}`)
} finally {
  await browser.close()
  await server.close()
}
process.exit(failure ? 1 : 0)
