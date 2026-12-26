// Comments by hand (comments-by-hand-1216, rules H1-H10): a person selects something in a drawing
// and comments on exactly that, with the real mouse and keyboard, through the development host.
// The drawing is made with the engine beforehand (a rectangle, an ellipse and a line of type on one
// artboard); commands otherwise only read the state back for a check (`comment.list`, inspect).
//
//   node tests/comments-by-hand.mjs <chromium|webkit> [--record <dir>]
//
// Without --record it is a test: every check must pass (exit status 1 otherwise). With --record it
// goes on after a failed check, takes a PNG of the 1440x900 page after each step into <dir> and
// writes <dir>/result.json. A check that needs what the installed @kition/sdk lacks is skipped and
// says so (found from the installed package, not from its version). Needs the engine built into
// public/ (pnpm run engine). Run it with no HTTP proxy set.
import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import init, { VectorDocument } from '../public/engine/kition_vector_kit.js'

const which = process.argv[2] ?? 'chromium'
const at = process.argv.indexOf('--record')
const record = at > 0 ? resolve(process.argv[at + 1] ?? 'test-results/comments-by-hand') : null
if (record) mkdirSync(record, { recursive: true })
const commit = (() => {
  if (process.env.KIT_COMMIT) return process.env.KIT_COMMIT
  try {
    return execFileSync('git', ['rev-parse', 'HEAD'], { cwd: fileURLToPath(new URL('..', import.meta.url)), encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
  } catch {
    return 'unknown'
  }
})()
/**
 * Whether the installed @kition/sdk has the shared comment additions of its next release (the
 * selection's button, and with it the keyboard given back to the document after a comment field
 * closes, H10).
 */
const sdkNext = (() => {
  try {
    const types = readFileSync(fileURLToPath(new URL('../node_modules/@kition/sdk/dist/types/kit-editor/src/index.d.ts', import.meta.url)), 'utf8')
    return /CommentSelectionButton/.test(types)
  } catch {
    return false
  }
})()

// The drawing: one artboard, a rectangle, an ellipse and a line of type.
const SENTENCE = 'Launch the beta to the first fifty teams in March'
const WORDS = 'fifty teams'
await init({ module_or_path: await readFile(new URL('../public/engine/kition_vector_kit_bg.wasm', import.meta.url)) })
const fixture = VectorDocument.create('Sample.kvector', 800, 600)
const make = (command, params) => JSON.parse(fixture.execute(command, JSON.stringify(params)))
const rect = make('shape.rectangle', { x: 80, y: 90, width: 220, height: 150 }).id
const ellipse = make('shape.ellipse', { x: 380, y: 100, width: 200, height: 140 }).id
const text = make('text.add', { x: 80, y: 400, text: SENTENCE, fontSize: 30 }).id
make('edit.deselectAll', {})
const drawing = Buffer.from(fixture.save('Sample.kvector'))
fixture.free()

const server = await createServer({ configFile: fileURLToPath(new URL('../vite.config.ts', import.meta.url)), server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const origin = `http://127.0.0.1:${server.httpServer.address().port}`
const browser = await (which === 'webkit' ? webkit.launch() : chromium.launch({ args: process.platform === 'linux' ? ['--font-render-hinting=none'] : [] }))
const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
context.setDefaultTimeout(15000)
const page = await context.newPage()
// The editor's autosave off: this test saves with Cmd+S when the drawing is ready for the next person.
await page.addInitScript(() => window.localStorage.setItem('kit.vector.autosave', 'off'))
const errors = []
page.on('pageerror', (error) => errors.push(error.message))
await page.route('**/sample/Sample.kvector', (route) => route.fulfill({ body: drawing }))
const kit = page.frameLocator('#kit')
const mod = (await page.evaluate(() => /Mac|iPhone|iPad/i.test(navigator.platform))) ? 'Meta' : 'Control'
// Cmd/Ctrl+Alt+M is Object › Envelope Distort › Make with Mesh… here: New Comment has its own key.
const NEW_COMMENT_KEY = `${mod}+Alt+Shift+KeyM`

/** A failed check: the step ends with this note (in a test, the run fails). */
class Check extends Error {
  constructor(note, status = 'fail') {
    super(note)
    this.status = status
  }
}
const check = (ok, note, status = 'fail') => {
  if (!ok) throw new Check(note, status)
}
const steps = []
let current = null
/** A check the installed SDK cannot pass yet: said, and noted in the step, not failed. */
function skip(name, reason) {
  console.log(`  SKIP ${which} ${current?.id ?? '-'} ${name} - ${reason}`)
  current?.skipped.push(`${name}: ${reason}`)
}
/** Waits until a thread opened beside its marker has finished appearing (it fades in). */
async function settled() {
  const shown = kit.locator('[data-testid$="-popover"]')
  if ((await shown.count()) && sdkNext) await kit.locator('[data-testid$="-popover"][data-shown]').first().waitFor({ timeout: 3000 }).catch(() => undefined)
  await page.waitForTimeout(450)
}
/** A picture of this moment of the step, `<id>-<what>.png`; `main`: the step's picture (its `shot`). */
async function snap(what, main = false) {
  if (!record || !current) return
  await settled()
  const name = `${current.id}-${what}.png`
  await page.screenshot({ path: join(record, name) }).catch(() => undefined)
  if (main) current.shot = name
}
async function step(id, rule, title, run) {
  let status = 'pass'
  let note
  current = { id, shot: null, skipped: [] }
  try {
    await run()
  } catch (error) {
    status = error instanceof Check ? error.status : 'fail'
    note = error instanceof Check ? error.message : `error: ${String(error?.message ?? error).split('\n')[0]}`
  }
  // No step ends with an error shown to the person ("The command failed").
  const failedToast = kit.locator('.kui-toast[data-level="error"]')
  if (status === 'pass' && (await visible(failedToast))) {
    status = 'fail'
    note = `an error shows: ${(await failedToast.first().textContent())?.trim()}`
  }
  if (status === 'pass' && current.skipped.length) note = `skipped: ${current.skipped.join('; ')}`
  let shot = current.shot
  if (record && !shot) {
    shot = `${id}.png`
    await settled()
    await page.screenshot({ path: join(record, shot) }).catch(() => undefined)
  }
  current = null
  steps.push({ id, rule, title, status, ...(note ? { note } : {}), ...(record ? { shot } : {}) })
  console.log(`${status.toUpperCase()} ${which} ${id}${note ? ` - ${note}` : ''}`)
}

const until = async (test, tries = 60) => {
  for (let i = 0; i < tries; i += 1) {
    if (await test().catch(() => false)) return true
    await page.waitForTimeout(100)
  }
  return false
}
const visible = async (locator) => (await locator.count()) > 0 && (await locator.first().isVisible())
const boxOf = async (locator) => ((await visible(locator)) ? locator.first().boundingBox() : null)
const details = async () => (await page.evaluate(async () => window.devHost.connection().ai.inspect({ origin: 'system' }))).details
const threads = async () => {
  const answer = await page.evaluate(() => window.devHost.connection().ai.run([{ command: 'comment.list', params: {} }], false, { origin: 'system' })).catch(() => null)
  return answer?.completed?.[0]?.result?.threads ?? []
}
const threadOf = async (id) => (await threads()).find((t) => t.id === id) ?? null
const nodes = async () => (await details()).layers.flatMap((layer) => layer.children)
const nodeOf = async (id) => (await nodes()).find((node) => node.id === id) ?? null
const selection = async () => (await details()).selection
const typing = async () => (await details()).typing
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const shape = (id) => `shape:${id}`
const surface = kit.getByTestId('kit-canvas-surface')
/**
 * Where a drawing's point is on the page: found from the white artboard in the canvas's pixels
 * (the drawing has one artboard, wholly in view).
 */
async function calibrate() {
  await page.waitForTimeout(300)
  const box = await surface.boundingBox()
  const found = await surface.evaluate((canvas) => {
    const { width: w, height: h } = canvas
    const data = canvas.getContext('2d').getImageData(0, 0, w, h).data
    const columns = new Uint32Array(w)
    const rows = new Uint32Array(h)
    for (let y = 0; y < h; y += 1) {
      for (let x = 0; x < w; x += 1) {
        const i = (y * w + x) * 4
        if (data[i] === 255 && data[i + 1] === 255 && data[i + 2] === 255) {
          columns[x] += 1
          rows[y] += 1
        }
      }
    }
    const span = (counts) => {
      const most = Math.max(...counts)
      const first = counts.findIndex((count) => count > most / 2)
      let last = counts.length - 1
      while (last > first && counts[last] <= most / 2) last -= 1
      return [first, last]
    }
    const [x0, x1] = span(columns)
    const [y0] = span(rows)
    return { x0, y0, x1, scale: canvas.width / canvas.clientWidth }
  })
  const board = (await details()).artboards[0].frame
  const zoom = (found.x1 - found.x0 + 1) / found.scale / board.width
  const left = box.x + found.x0 / found.scale - board.x * zoom
  const top = box.y + found.y0 / found.scale - board.y * zoom
  return { zoom, toScreen: (x, y) => ({ x: left + x * zoom, y: top + y * zoom }), toDrawing: (x, y) => ({ x: (x - left) / zoom, y: (y - top) / zoom }) }
}
/** An object's box on the page, in page pixels (the view found again: a panel shown or hidden moves it). */
async function screenBox(id) {
  const frame = (await nodeOf(id))?.frame
  const view = await calibrate()
  if (!frame) return null
  const a = view.toScreen(frame.x, frame.y)
  const b = view.toScreen(frame.x + frame.width, frame.y + frame.height)
  return { x: a.x, y: a.y, width: b.x - a.x, height: b.y - a.y }
}
const centre = async (id) => {
  const b = await screenBox(id)
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 }
}
const near = (a, b, by = 4) => Math.abs(a - b) <= by
const overlaps = (a, b) => a && b && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
const panel = kit.getByTestId('vector-comments-panel')
const composer = kit.getByTestId('vector-comments-panel-composer-input')
const newThread = kit.getByTestId('vector-comments-panel-new-thread')
const marker = (thread) => kit.getByTestId(`vector-comment-marker-${thread}`)
const popover = (thread) => kit.getByTestId(`vector-comment-marker-${thread}-popover`)
const panelRow = (thread) => kit.locator(`[data-testid="vector-comments-panel-thread"][data-thread="${thread}"]`)
const pending = kit.getByTestId('vector-comment-pending')
const placeMode = kit.getByTestId('vector-comment-place')
const canvasMenu = kit.getByTestId('vector-canvas-menu')
const commentRow = kit.getByTestId('vector-canvas-menu-comment-add')
const workspace = () => kit.locator('.kui-app').first().focus()
/** Where a thread's pin points (its bottom-left corner), in page pixels; null without a pin. */
const pinAt = async (thread) => {
  const box = await boxOf(marker(thread))
  return box ? { x: box.x, y: box.y + box.height } : null
}
/** Whether the thread's pin is at the object's top-right corner. */
const pinOnCorner = async (thread, id) => {
  const pin = await pinAt(thread)
  const box = await screenBox(id)
  return Boolean(pin && box && near(pin.x, box.x + box.width) && near(pin.y, box.y))
}
async function showPanel(shown) {
  if ((await visible(panel)) === shown) return
  const button = kit.locator('.kui-frame-top [data-kit-ui-id="command:view.comments"]')
  if (!(await visible(button))) return
  await button.first().click()
  await until(async () => (await visible(panel)) === shown, 30)
}
/** Starts a thread from the panel's New. */
async function panelNew() {
  await showPanel(true)
  const start = (await kit.getByTestId('vector-comments-panel-new').count()) ? kit.getByTestId('vector-comments-panel-new') : kit.getByTestId('vector-comments-panel-empty-new')
  if (await visible(start)) await start.click()
}
/** Types a comment in the open field and sends it with Mod+Enter. */
async function send(words) {
  const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
  if (!focused) await composer.click()
  await page.keyboard.type(words)
  await page.keyboard.press(`${mod}+Enter`)
}
/** Cancels an open comment field (Escape in it), and a place being asked for. */
async function cancelField() {
  if (await visible(composer)) {
    const focused = await composer.evaluate((node) => node === node.ownerDocument.activeElement).catch(() => false)
    if (!focused) await composer.click()
    await page.keyboard.press('Escape')
  }
  if (await visible(placeMode)) await page.keyboard.press('Escape')
  await until(async () => !(await visible(composer)) && !(await visible(placeMode)), 20)
}
/** Opens the canvas menu at a page point; answers its New Comment row, or null. */
async function contextRow(x, y) {
  await page.mouse.click(x, y, { button: 'right' })
  await canvasMenu.first().waitFor({ timeout: 3000 }).catch(() => undefined)
  return (await visible(commentRow)) ? commentRow : null
}
async function closeMenu() {
  if (await visible(canvasMenu)) await page.keyboard.press('Escape')
  await until(async () => !(await visible(canvasMenu)), 10)
}
/** A press on the empty artboard below the type: nothing selected. */
async function pressEmpty() {
  const spot = (await calibrate()).toScreen(600, 540)
  await page.mouse.click(spot.x, spot.y)
  await until(async () => (await selection()).length === 0, 20)
}
/** Picks the Selection tool, as a person does after typing (Escape, then the tool's button). */
async function selectionTool() {
  if ((await typing())?.editing !== null) {
    await page.keyboard.press('Escape')
    await until(async () => (await typing())?.editing === null, 20)
  }
  const button = kit.getByTestId('vector-tool-selection')
  if ((await button.getAttribute('aria-pressed').catch(() => null)) !== 'true') {
    await button.click()
    await until(async () => (await button.getAttribute('aria-pressed').catch(() => null)) === 'true', 20)
  }
}
async function selectObject(id) {
  await selectionTool()
  // The canvas may still be settling after the panel was shown or hidden: the object is found
  // again until a press selects it.
  let at = null
  for (let i = 0; i < 3; i += 1) {
    at = await centre(id)
    await page.mouse.click(at.x, at.y)
    if (await until(async () => same(await selection(), [id]), 20)) break
    await page.waitForTimeout(300)
  }
  return at
}
async function openDrawing(role) {
  const query = new URLSearchParams({ locale: 'en-US', modes: 'menus', ...(role ? { role } : {}) })
  if (page.url().startsWith(origin)) {
    await page.evaluate(async (search) => {
      history.replaceState(null, '', `${location.pathname}?${search}`)
      await window.devHost.reload()
    }, query.toString())
  } else {
    await page.goto(`${origin}/dev.html?${query}`)
  }
  await page.waitForFunction(() => document.getElementById('status')?.textContent?.includes(' open in '), null, { timeout: 90000 })
  await kit.locator('.kui-app[data-ready="true"]').waitFor({ timeout: 60000 })
  await surface.waitFor()
  await page.waitForTimeout(1200)
}
let posted = null
let words = null

try {
  await openDrawing(null)

  await step('1-select', ['H1'], 'Double-click the line of type and drag over two of its words', async () => {
    const at = await centre(text)
    await page.mouse.dblclick(at.x, at.y)
    check(await until(async () => (await typing())?.editing === text, 30), 'double-clicking the type does not edit it')
    const start = SENTENCE.indexOf(WORDS)
    const end = start + WORDS.length
    // Where the characters are: a click puts the caret down, and the caret's place is read back.
    const box = await screenBox(text)
    const y = box.y + box.height / 2
    const place = async (index) => {
      let x = box.x + (box.width * index) / SENTENCE.length
      for (let i = 0; i < 6; i += 1) {
        await page.waitForTimeout(550)
        await page.mouse.click(x, y)
        await until(async () => (await typing())?.editing === text, 10)
        const now = await typing()
        if (now.start === index) return x
        x += ((index - now.start) * box.width) / SENTENCE.length / 2
      }
      return x
    }
    const from = await place(start)
    const to = await place(end)
    await page.waitForTimeout(550)
    await page.mouse.move(from, y)
    await page.mouse.down()
    await page.mouse.move(to, y, { steps: 10 })
    await page.mouse.up()
    await until(async () => {
      const t = await typing()
      return t.editing === text && SENTENCE.slice(t.start, t.end) === WORDS
    }, 30)
    const now = await typing()
    words = now.editing === text ? SENTENCE.slice(now.start, now.end) : null
    check(words && words.trim().length > 3, `no words are selected after the drag (${JSON.stringify(now)})`)
    check(words === WORDS, `the drag selected ${JSON.stringify(words)}, not ${JSON.stringify(WORDS)}`)
  })

  await step('2-start', ['H3', 'H4', 'H1'], 'Start a comment from the right-click menu on the selected words', async () => {
    const box = await screenBox(text)
    const row = await contextRow(box.x + box.width * 0.7, box.y + box.height / 2)
    await snap('menu')
    let missing = null
    if (row) await row.click()
    else {
      missing = 'the menu on the type has no New Comment row'
      await closeMenu()
      await page.keyboard.press(NEW_COMMENT_KEY)
      if (!(await until(async () => visible(composer), 20))) await panelNew()
    }
    check(await until(async () => visible(composer), 30), missing ? `${missing}, and no comment field opened otherwise` : 'no comment field opened', missing ? 'missing' : 'fail')
    await snap('field', true)
    const quote = newThread.locator('.kui-comment-quote')
    const shownQuote = (await until(async () => visible(quote), 20)) ? await quote.textContent() : null
    check(shownQuote === words, `the field does not show the quoted words (${JSON.stringify(shownQuote)})`)
    check(await until(async () => visible(pending), 20), 'the type is not marked while the comment is written')
    const mark = await boxOf(pending)
    check(mark && overlaps(mark, box), `the mark is not on the type: ${JSON.stringify({ mark, box })}`)
    if (missing) throw new Check(missing, 'missing')
  })

  await step('3-posted', ['H1', 'H5'], 'Type a sentence and send it, then close the panel', async () => {
    const before = new Set((await threads()).map((t) => t.id))
    if (!(await visible(composer))) {
      await selectObject(text)
      await panelNew()
    }
    check(await visible(composer), 'there is no comment field to write in', 'missing')
    await send('Fifty is too many for the first week.')
    check(await until(async () => (await threads()).some((t) => !before.has(t.id))), 'the comment was not posted')
    posted = (await threads()).find((t) => !before.has(t.id))
    await showPanel(false)
    check(same(posted.anchor.ids, [shape(text)]), `the thread is not on the type: ${JSON.stringify(posted.anchor)}`)
    check(posted.anchor.quote === words, `the thread does not carry the quoted words: ${JSON.stringify(posted.anchor)}`)
    check(await until(async () => pinOnCorner(posted.id, text), 30), "no pin at the type's top-right corner")
    check(!(await visible(pending)), 'the place is still marked as pending after sending')
  })

  await step('4-mark-press', ['H6'], 'Press the pin', async () => {
    check(posted, 'no thread to press', 'missing')
    await showPanel(false)
    await page.keyboard.press('Escape')
    check(await visible(marker(posted.id)), 'there is no pin to press', 'missing')
    await marker(posted.id).click()
    const beside = popover(posted.id)
    if (!(await until(async () => visible(beside), 20))) {
      const opened = await visible(panel)
      await snap('thread', true)
      throw new Check(opened ? 'the pin opens the panel, not the thread beside it' : 'pressing the pin shows nothing')
    }
    await snap('thread', true)
    const shown = await boxOf(beside)
    const box = await screenBox(text)
    check(!overlaps(shown, box), `the thread covers the type it is about: ${JSON.stringify({ thread: shown, type: box })}`)
    check((await beside.textContent()).includes('Fifty is too many for the first week.'), 'the thread beside the pin has not its comment')
    await page.keyboard.press('Escape')
    await until(async () => !(await visible(beside)), 20)
  })

  await step('5-panel-to-place', ['H7', 'H5'], 'Scroll the type out of view, then select the thread in the panel with the mouse', async () => {
    check(posted, 'no thread to select', 'missing')
    await page.keyboard.press('Escape')
    const area = await surface.boundingBox()
    await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2)
    for (let i = 0; i < 12; i += 1) await page.mouse.wheel(0, 400)
    await page.waitForTimeout(300)
    await snap('away')
    await showPanel(true)
    const row = panelRow(posted.id)
    check(await visible(row), 'the thread is not listed in the panel', 'missing')
    await row.click()
    check(
      await until(async () => {
        const pin = await pinAt(posted.id)
        const canvas = await surface.boundingBox()
        return pin && pin.x > canvas.x && pin.x < canvas.x + canvas.width && pin.y > canvas.y && pin.y < canvas.y + canvas.height
      }, 40),
      'the pin is not in view after selecting the thread',
    )
    await snap('back', true)
    check((await marker(posted.id).first().getAttribute('data-selected')) !== null, 'the pin is not drawn stronger')
    check(same(await selection(), [text]), `the type is not selected: ${JSON.stringify(await selection())}`)
  })

  await step('6-edit-follows', ['H8'], 'Drag the type, type in it, then delete it; undo', async () => {
    check(posted, 'no thread to follow', 'missing')
    await showPanel(false)
    // The view as it was: the whole artboard (Cmd+0 fits it).
    await workspace()
    await page.keyboard.press(`${mod}+0`)
    await page.waitForTimeout(500)
    const before = (await nodeOf(text)).frame
    const from = await selectObject(text)
    await page.mouse.move(from.x, from.y)
    await page.mouse.down()
    for (let i = 1; i <= 10; i += 1) await page.mouse.move(from.x + 8 * i, from.y - 6 * i)
    await page.mouse.up()
    check(await until(async () => (await nodeOf(text)).frame.y < before.y - 20, 30), 'the type was not dragged')
    check(await until(async () => pinOnCorner(posted.id, text), 30), 'the pin does not follow the type when it is dragged')
    await snap('moved')
    // Words typed at the start of the type: the thread stays on it, and the pin at its corner.
    const box = await screenBox(text)
    await page.mouse.dblclick(box.x + 3, box.y + box.height / 2)
    await until(async () => (await typing())?.editing === text, 20)
    await page.keyboard.press('Home')
    await page.keyboard.type('Soon: ')
    await page.keyboard.press('Escape')
    check(await until(async () => ((await nodeOf(text))?.text ?? '').startsWith('Soon: '), 30), 'the words were not typed')
    check(await until(async () => pinOnCorner(posted.id, text), 30), 'the pin does not follow the wider type')
    check(same((await threadOf(posted.id))?.anchor?.ids, [shape(text)]), 'typing moved the thread off the type')
    await snap('typed')
    // Deleted: the thread stays, marked as having lost its place.
    await selectObject(text)
    await page.keyboard.press('Delete')
    check(await until(async () => (await threadOf(posted.id))?.orphaned === true), `with the type deleted the thread is not orphaned: ${JSON.stringify(await threadOf(posted.id))}`)
    check(!(await visible(marker(posted.id))), 'a pin is still drawn for deleted type')
    await showPanel(true)
    check(await until(async () => visible(kit.locator(`[data-testid="vector-comments-panel-thread"][data-thread="${posted.id}"][data-orphaned]`)), 30), 'the panel does not show the thread as having lost its place')
    await snap('gone', true)
    await showPanel(false)
    await workspace()
    await page.keyboard.press(`${mod}+z`)
    check(await until(async () => (await threadOf(posted.id))?.orphaned !== true), 'undo does not put the thread back on its type')
    check(await until(async () => pinOnCorner(posted.id, text), 30), 'undo does not bring the pin back')
  })

  // Saved now, for the next people to open.
  await workspace()
  await page.keyboard.press(`${mod}+s`)
  await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), 50)
  const kept = (await threads()).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned: orphaned === true }))

  await step('7-commenter', ['H9', 'H3'], 'Reopen as a person who may only comment; press the rectangle, start a comment from its menu, send it', async () => {
    await openDrawing('commenter')
    const at = await centre(rect)
    await page.mouse.click(at.x, at.y)
    check(await until(async () => same(await selection(), [rect]), 20), 'a person who may only comment cannot select the rectangle')
    const row = await contextRow(at.x, at.y)
    await snap('menu')
    let missing = null
    if (row) await row.click()
    else {
      missing = "the rectangle's menu has no New Comment row for a person who may only comment"
      await closeMenu()
      await panelNew()
    }
    check(await until(async () => visible(composer), 30), missing ? `${missing}, and the panel has no New either` : 'no comment field opened', missing ? 'missing' : 'fail')
    check(await until(async () => visible(pending), 20), 'the rectangle is not marked while the comment is written')
    const before = (await threads()).length
    await send('A commenter asks for a softer corner.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    const mine = (await threads()).find((t) => t.comments[0]?.body === 'A commenter asks for a softer corner.')
    await showPanel(false)
    check(mine && same(mine.anchor.ids, [shape(rect)]), `the thread is not on the rectangle: ${JSON.stringify(mine?.anchor)}`)
    check(await until(async () => pinOnCorner(mine.id, rect), 30), "the commenter's thread has no pin at the rectangle's corner")
    await snap('posted', true)
    // With nothing selected, New Comment asks a commenter for a place too, and Escape cancels it.
    await pressEmpty()
    await panelNew()
    check(await until(async () => visible(placeMode), 20), 'New Comment with nothing selected does not ask a commenter for a place')
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)) && !(await visible(composer)), 20), "Escape does not cancel a commenter's place")
    await showPanel(false)
    if (missing) throw new Check(missing, 'missing')
  })

  await step('8-reopen', ['H5', 'H8'], 'Reopen the saved drawing as its editor', async () => {
    await openDrawing(null)
    const back = (await threads()).map(({ id, anchor, resolved, orphaned }) => ({ id, anchor, resolved, orphaned: orphaned === true })).filter((t) => kept.some((k) => k.id === t.id))
    check(kept.length > 0, 'there was no thread to keep', 'missing')
    check(same(back, kept), `the threads differ after reopening: ${JSON.stringify(back)} != ${JSON.stringify(kept)}`)
    if (posted) check(await until(async () => pinOnCorner(posted.id, text), 30), "the pin is not at the type's corner after reopening")
  })

  await step('9-entries', ['H3'], "Start New Comment from the panel, the shortcut, the context menus and the selection's button", async () => {
    const entries = []
    // Entries the kit has no way to give yet: said, the step `missing` when nothing else fails.
    const missingEntries = []
    const opened = async () => until(async () => visible(composer), 20)
    // The panel's New.
    await showPanel(false)
    await selectObject(ellipse)
    await panelNew()
    entries.push(['the panel New', (await opened()) ? null : 'the panel has no New'])
    await cancelField()
    // The shortcut.
    await showPanel(false)
    await selectObject(ellipse)
    await workspace()
    await page.keyboard.press(NEW_COMMENT_KEY)
    entries.push(['the shortcut', (await opened()) ? null : `${NEW_COMMENT_KEY} does not start a comment`])
    await cancelField()
    // The menu on an object.
    await showPanel(false)
    const at = await selectObject(ellipse)
    let row = await contextRow(at.x, at.y)
    await snap('menu', true)
    if (row) await row.click()
    entries.push(["the object's menu", row && (await opened()) ? null : "the object's menu has no New Comment"])
    await closeMenu()
    await cancelField()
    // The menu on several objects: they are all the thread's.
    await showPanel(false)
    await pressEmpty()
    const pa = await centre(rect)
    const pb = await centre(ellipse)
    await page.mouse.click(pa.x, pa.y)
    await page.keyboard.down('Shift')
    await page.mouse.click(pb.x, pb.y)
    await page.keyboard.up('Shift')
    await until(async () => (await selection()).length === 2, 20)
    row = await contextRow(pb.x, pb.y)
    if (row) await row.click()
    let several = row ? null : 'the menu on several objects has no New Comment'
    if (row && (await opened())) {
      const outlined = await pending.count()
      if (outlined < 2) several = `only ${outlined} of the 2 objects is marked while the comment is written`
    }
    entries.push(['the menu on several objects', several])
    await closeMenu()
    await cancelField()
    // The menu on the empty artboard: a thread at the point pressed.
    await showPanel(false)
    await pressEmpty()
    const blank = (await calibrate()).toScreen(650, 520)
    row = await contextRow(blank.x, blank.y)
    if (row) await row.click()
    let blankNote = row ? null : 'the menu on the empty artboard has no New Comment'
    if (row) {
      if (!(await opened())) blankNote = 'the menu on the empty artboard does not start a comment'
      else {
        // The field shows in the panel and the canvas narrows: the point pressed, where it is now.
        await page.waitForTimeout(400)
        const now = (await calibrate()).toScreen(650, 520)
        const mark = await boxOf(pending)
        if (!mark || !near(mark.x + mark.width / 2, now.x, 6) || !near(mark.y + mark.height / 2, now.y, 6)) blankNote = `the point pressed is not marked: ${JSON.stringify({ mark, now })}`
      }
    }
    entries.push(['the menu on the empty artboard', blankNote])
    await closeMenu()
    await cancelField()
    // The selection's button: the shared one comes with the next @kition/sdk.
    await showPanel(false)
    await selectObject(ellipse)
    const button = kit.locator('[data-testid$="-comment-selection"], [data-testid="vector-selection-comment"]')
    if (await visible(button)) {
      await button.first().click()
      entries.push(["the selection's button", (await opened()) ? null : "the selection's button does not start a comment"])
      await cancelField()
    } else if (!sdkNext) skip("the selection's button", 'the installed @kition/sdk has no CommentSelectionButton (the shared selection button comes with its next release)')
    else missingEntries.push(["the selection's button", 'there is no comment button beside the selection (the kit takes up the shared one in the round after its release)'])
    await showPanel(false)
    for (const [name, why] of entries) console.log(`  ${why ? 'FAIL' : 'PASS'} ${which} 9-entries ${name}${why ? ` - ${why}` : ''}`)
    for (const [name, why] of missingEntries) console.log(`  MISSING ${which} 9-entries ${name} - ${why}`)
    const failed = entries.filter(([, why]) => why)
    // None of the entries is there at all: the drawing has no way to start a comment.
    check(!failed.length, failed.map(([, why]) => why).join('; '), failed.length === entries.length ? 'missing' : 'fail')
    check(!missingEntries.length, missingEntries.map(([, why]) => why).join('; '), 'missing')
  })

  let pointed = null
  await step('10-nothing', ['H2', 'H4', 'H5'], 'With nothing selected, New Comment, Escape; again, then press a place on the artboard and send', async () => {
    await showPanel(false)
    await pressEmpty()
    const before = (await threads()).length
    await panelNew()
    const armed = await until(async () => visible(placeMode), 20)
    await snap('place')
    if (!armed) {
      if (await visible(composer)) {
        await send('Nothing was selected.')
        await until(async () => (await threads()).length > before, 20)
        const made = (await threads()).at(-1)
        throw new Check(`New Comment with nothing selected does not ask for a place: the thread went to ${JSON.stringify(made?.anchor ?? null)}`)
      }
      throw new Check('New Comment with nothing selected does nothing', 'missing')
    }
    await page.keyboard.press('Escape')
    check(await until(async () => !(await visible(placeMode)), 20), 'Escape does not cancel pressing a place')
    check(!(await visible(composer)), 'Escape leaves the comment field open')
    check((await threads()).length === before, 'Escape left a thread')
    await showPanel(false)
    await workspace()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(placeMode), 20), 'New Comment does not ask for a place again')
    // The panel shows the new comment's field and the canvas narrows: the place is found where it is now.
    await page.waitForTimeout(400)
    const spot = (await calibrate()).toScreen(640, 500)
    await page.mouse.click(spot.x, spot.y)
    check(await until(async () => visible(composer), 20), 'pressing a place does not open the comment field')
    check(await until(async () => visible(pending), 20), 'the place pressed is not marked while the comment is written')
    await snap('pending')
    await send('Leave this corner empty.')
    check(await until(async () => (await threads()).length === before + 1), 'the comment was not posted')
    pointed = (await threads()).find((t) => t.comments[0]?.body === 'Leave this corner empty.')
    const board = (await details()).artboards[0]
    check(pointed && pointed.anchor.page === board.id && !pointed.anchor.ids?.length && near(pointed.anchor.point?.x, 640 - board.frame.x, 3) && near(pointed.anchor.point?.y, 500 - board.frame.y, 3), `the thread is not at the pressed place: ${JSON.stringify(pointed?.anchor)}`)
    check(await until(async () => visible(marker(pointed.id)), 20), 'the place has no pin')
    const pin = await pinAt(pointed.id)
    check(near(pin.x, spot.x, 3) && near(pin.y, spot.y, 3), `the pin is not at the place pressed: ${JSON.stringify({ pin, spot })}`)
    await snap('posted', true)
    // Resolved: no pin, unless it is the thread selected in the panel.
    await showPanel(true)
    await panelRow(pointed.id).click()
    await panelRow(pointed.id).getByTestId('vector-comments-panel-thread-resolve').click()
    check(await until(async () => (await threadOf(pointed.id))?.resolved === true), 'the thread was not resolved')
    if (posted) await panelRow(posted.id).click()
    check(await until(async () => !(await visible(marker(pointed.id))), 20), 'a resolved thread keeps its pin')
    await panelRow(pointed.id).click()
    check(await until(async () => visible(marker(pointed.id)), 20), 'a resolved thread selected in the panel shows no pin')
    await snap('resolved-selected')
  })

  await step('11-keyboard', ['H10'], 'After sending, and after Escape in the field, the next key goes to the drawing', async () => {
    await showPanel(false)
    // The thread chosen in step 10 moved the view: the whole artboard again (Cmd+0 fits it).
    await workspace()
    await page.keyboard.press(`${mod}+0`)
    await page.waitForTimeout(500)
    await selectObject(ellipse)
    check(same(await selection(), [ellipse]), `the ellipse is not selected: ${JSON.stringify({ selection: await selection(), typing: (await typing())?.editing, frame: (await nodeOf(ellipse))?.frame })}`)
    await workspace()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(pending), 20), 'the ellipse is not marked as the new comment\'s place')
    check(await until(async () => visible(composer), 20), 'no comment field opened', (await kit.locator('.kui-frame-top [data-kit-ui-id="command:view.comments"]').count()) ? 'fail' : 'missing')
    await send('Check the keyboard.')
    await page.waitForTimeout(400)
    const where = () =>
      kit.locator('body').evaluate(() => {
        const now = document.activeElement
        if (!now || now === document.body) return 'none'
        return now.closest('[data-testid="vector-comments-panel"]') ? 'panel' : now.classList.contains('kui-app') ? 'workspace' : now.getAttribute('data-testid') ?? now.tagName
      })
    const x = async () => (await nodeOf(ellipse)).frame.x
    let was = await x()
    await page.keyboard.press('ArrowRight')
    if (!(await until(async () => (await x()) !== was, 15))) {
      const focus = await where()
      if (!sdkNext) skip('after sending, the next key goes to the drawing', `the keyboard is in ${focus}: the installed @kition/sdk does not give it back (H10)`)
      else throw new Check(`after sending, Right Arrow does not reach the drawing (the keyboard is in ${focus})`)
    }
    await workspace()
    await page.keyboard.press(NEW_COMMENT_KEY)
    check(await until(async () => visible(composer), 20), 'no comment field opened the second time')
    await page.keyboard.press('Escape')
    await page.waitForTimeout(300)
    check(!(await visible(composer)), 'Escape does not close the comment field')
    was = await x()
    await page.keyboard.press('ArrowLeft')
    if (!(await until(async () => (await x()) !== was, 15))) {
      const focus = await where()
      if (!sdkNext) skip('after Escape, the next key goes to the drawing', `the keyboard is in ${focus}: the installed @kition/sdk does not give it back (H10)`)
      else throw new Check(`after Escape, Left Arrow does not reach the drawing (the keyboard is in ${focus})`)
    }
  })

  await step('12-viewer', ['H9', 'H5', 'H6'], 'Reopen as a person who may only view: see the pins, open a thread, no New', async () => {
    await workspace()
    await page.keyboard.press(`${mod}+s`)
    await until(async () => page.evaluate(() => window.devHost.changes.at(-1)?.dirty === false), 50)
    await openDrawing('viewer')
    const first = (await threads()).find((t) => !t.orphaned && !t.resolved && t.anchor.ids?.length)
    check(first, 'no thread to open', 'missing')
    check(await until(async () => visible(marker(first.id)), 30), 'a viewer sees no pins')
    const zoom = (await calibrate()).zoom
    await marker(first.id).click()
    check(await until(async () => (await visible(popover(first.id))) || (await visible(panel)), 20), 'pressing a pin shows no thread')
    await snap('thread', true)
    check(await visible(popover(first.id)), 'the pin opens the panel, not the thread beside it')
    // The object, from its pin at its top-right corner (the view may have moved to make room).
    const frame = (await nodeOf(Number(first.anchor.ids[0].replace('shape:', ''))))?.frame
    const pin = await pinAt(first.id)
    const about = frame && pin ? { x: pin.x - frame.width * zoom, y: pin.y, width: frame.width * zoom, height: frame.height * zoom } : null
    const shown = await boxOf(popover(first.id))
    check(!overlaps(shown, about), `the thread covers the object it is about: ${JSON.stringify({ thread: shown, object: about })}`)
    await page.keyboard.press('Escape')
    await showPanel(true)
    check(!(await visible(kit.getByTestId('vector-comments-panel-new'))) && !(await visible(kit.getByTestId('vector-comments-panel-empty-new'))), 'a viewer has New in the panel')
    await showPanel(false)
    await workspace()
    await page.keyboard.press(NEW_COMMENT_KEY)
    await page.waitForTimeout(500)
    check(!(await visible(composer)) && !(await visible(placeMode)), 'the shortcut starts a comment for a viewer')
  })
} catch (error) {
  console.log(`FAIL ${which} setup - ${error?.stack ?? error}`)
  steps.push({ id: 'setup', rule: [], title: 'Prepare the drawing', status: 'fail', note: String(error?.message ?? error).split('\n')[0] })
} finally {
  await browser.close()
  await server.close()
}
if (record) writeFileSync(join(record, 'result.json'), `${JSON.stringify({ kit: 'vector', browser: which, commit, steps, ...(errors.length ? { errors } : {}) }, null, 2)}\n`)
if (errors.length) console.log(`FAIL ${which} page errors - ${errors.join('; ')}`)
const failed = steps.filter((s) => s.status !== 'pass')
console.log(`${which}: comments by hand ${failed.length || errors.length ? `${failed.length} steps not passing` : 'passed'}`)
process.exit(!record && (failed.length || errors.length) ? 1 : 0)
