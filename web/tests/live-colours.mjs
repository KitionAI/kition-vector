import assert from 'node:assert/strict'
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { paintText } from '../src/inspected.ts'

const which = process.argv[2] ?? 'chromium'
const server = await createServer({ configFile: new URL('../vite.config.ts', import.meta.url).pathname, server: { port: 0, host: '127.0.0.1' }, logLevel: 'error' })
await server.listen()
const browser = await ({ chromium, webkit }[which]).launch()
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } })
  await page.addInitScript(() => {
    window.openChanges = 0
    const post = MessagePort.prototype.postMessage
    MessagePort.prototype.postMessage = function (message, ...rest) {
      if (message?.method === 'kdmState/changed') window.openChanges++
      return post.call(this, message, ...rest)
    }
  })
  // The editor's autosave off: this test says when it saves.
  await page.addInitScript(() => window.localStorage.setItem('kit.vector.autosave', 'off'))
  await page.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?live=1&presence=1&checkpoints=1')
  await page.waitForFunction(() => document.querySelector('#status').textContent.includes(' open in '), null, { timeout: 60000 })
  assert(await page.evaluate(() => window.devHost.connection().capabilities.includes('live-editing')), 'Vector announces ordered live editing to the host')
  const kit = page.frameLocator('#kit')
  const inspect = () => page.evaluate(async () => (await window.devHost.connection().ai.inspect({ origin: 'system' })).details)
  await page.evaluate(async () => {
    const mod = await import('/engine/kition_vector_kit.js')
    await mod.default()
    const drawing = mod.VectorDocument.create('Sample.kvector', 720, 540)
    for (const x of [140, 260]) drawing.execute('shape.rectangle', JSON.stringify({ x, y: 150, width: 64, height: 40 }))
    const bytes = drawing.save('Sample.kvector').slice().buffer
    drawing.free()
    await window.devHost.open('Sample.kvector', bytes)
    await window.devHost.connection().save()
  })
  async function waitForState(check, message) {
    const until = Date.now() + 30000
    while (Date.now() < until) {
      const current = await inspect()
      if (check(current)) return current
      await new Promise(resolve => setTimeout(resolve, 50))
    }
    throw new Error(message)
  }
  const initial = await inspect()
  const layer = initial.layers[0]
  const target = layer.children[0]
  const neighbour = layer.children[1]

  // A real second engine shares the agreed checkpoint. It also supplies the durable IDs.
  const ids = await page.evaluate(async ({ layer, target, neighbour }) => {
    const connection = window.devHost.connection()
    const { snapshot, blobs } = window.devHost.history.kdmState('Sample.kvector')
    const mod = await import('/engine/kition_vector_kit.js')
    await mod.default()
    const peer = mod.VectorDocument.openWithKdmState('Sample.kvector', new Uint8Array(), new Uint8Array(snapshot), new Uint8Array(blobs))
    peer.startLive(0n)
    let seq = 0
    window.remote = async (command, params) => {
      if (command === 'object.move') {
        peer.execute('select.set', JSON.stringify({ ids: params.ids }))
        const { ids: _, ...move } = params
        params = move
      }
      const result = JSON.parse(peer.execute(command, JSON.stringify(params)))
      const bytes = peer.exportLive()
      seq++
      await connection.live.receive(seq, bytes.slice().buffer, peer.blobs().slice().buffer)
      peer.acceptLive(BigInt(seq), bytes)
      return result
    }
    window.ackLocal = async () => {
      const batch = await connection.live.export()
      if (!batch.changes.byteLength) return
      seq++
      peer.addBlobs(new Uint8Array(batch.blobs))
      peer.receiveLive(BigInt(seq), new Uint8Array(batch.changes))
      await connection.live.accept(seq, batch.changes)
    }
    const { id: label } = await window.remote('text.add', { x: 360, y: 300, text: 'Vector', fontSize: 30 })
    const { nodes } = JSON.parse(peer.collaborationScene())
    const key = local => nodes.find(n => n.local === local)?.id
    return { layer: key(layer), target: key(target), neighbour: key(neighbour), label: key(label), localLabel: label }
  }, { layer: layer.id, target: target.id, neighbour: neighbour.id })
  assert(Object.values(ids).every(Boolean), 'every displayed node has a durable ID')
  const peer = { principal: 'peer-mira', name: 'Mira', color: '#bd4776' }
  const scope = JSON.stringify({ type: 'object', page: ids.layer, id: ids.target })
  const output = () => page.evaluate(async () => {
    const ai = window.devHost.connection().ai
    const encode = async format => (await ai.run([{ command: 'file.export', params: { format } }], false, { origin: 'system' })).completed[0].result.dataBase64
    return [await encode('svg'), await encode('pdf'), (await ai.preview(128)).png]
  })
  const before = await output()
  assert(before.every(Boolean), 'SVG, print PDF and thumbnail all have bytes')
  async function paint(kind, scheme) {
    await page.evaluate(({ kind, ids, scope, peer, scheme }) => {
      window.devHost.setScheme(scheme)
      const caret = { object: ids.label, field: 'text', offset: 2 }
      const person = { ...peer, selection: kind === 'selection' ? [ids.target] : [], ...(kind === 'caret' && { caret }) }
      window.devHost.setPeers([person], kind === 'lease' ? [{ scope, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }] : [])
    }, { kind, ids, scope, peer, scheme })
    const mark = kit.locator('[data-mark="' + kind + '"]').first()
    await mark.waitFor({ state: 'visible' })
    if (kind === 'caret') assert.equal(await mark.locator('.kui-collaborator-flag').textContent(), peer.name)
    const screenshot = await mark.screenshot({ path: 'test-results/live/' + which + '-' + scheme + '-' + kind + '.png' })
    const count = await page.evaluate(async encoded => {
      const img = new Image()
      img.src = 'data:image/png;base64,' + encoded
      await img.decode()
      const canvas = document.createElement('canvas')
      canvas.width = img.width
      canvas.height = img.height
      const ctx = canvas.getContext('2d')
      ctx.drawImage(img, 0, 0)
      const p = ctx.getImageData(0, 0, img.width, img.height).data
      let count = 0
      for (let i = 0; i < p.length; i += 4) if (p[i] === 189 && p[i + 1] === 71 && p[i + 2] === 118) count++
      return count
    }, screenshot.toString('base64'))
    assert(count >= 4, scheme + ' ' + kind + ' screenshot contains the peer colour')
    return mark.boundingBox()
  }
  let box
  for (const scheme of ['light', 'dark']) {
    for (const kind of ['selection', 'caret', 'lease']) box = await paint(kind, scheme)
    assert.deepEqual(await output(), before, 'peer marks are excluded from every output')
    await page.emulateMedia({ media: 'print' })
    assert(await kit.locator('[data-mark="lease"]').isHidden())
    await page.emulateMedia({ media: 'screen' })
  }
  const x = box.x + box.width / 2, y = box.y + box.height / 2
  async function drag() {
    await page.mouse.move(x, y)
    await page.mouse.down()
    await page.mouse.move(x + 20, y + 15, { steps: 4 })
    await page.mouse.up()
  }
  const history = (await inspect()).history
  await drag()
  await page.waitForFunction(() => document.querySelector('#status').textContent.includes('Mira'))
  assert.equal(await page.locator('#status span').evaluate(el => el.style.color), 'rgb(189, 71, 118)')
  const node = async id => (await inspect()).layers.flatMap(layer => layer.children).find(n => n.id === id)
  assert.deepEqual((await node(target.id)).frame, target.frame)
  assert.deepEqual((await inspect()).history, history)

  for (const [command, params] of [
    // The agent names the objects and the layer by their typed ids.
    ['object.setProps', { ids: [`shape:${target.id}`, `shape:${neighbour.id}`], fills: [{ color: { rgb: '#ff0000' } }] }],
    ['edit.delete', { ids: [`shape:${target.id}`] }],
    ['arrange.bringToFront', { ids: [`shape:${target.id}`] }],
    ['layer.delete', { ids: [`layer:${layer.id}`] }],
  ]) {
    const refusal = await page.evaluate(async ({ step }) => {
      try { await window.devHost.connection().ai.run([step], false) }
      catch (error) { return error.data }
    }, { step: { command, params } })
    assert.equal(refusal?.reason, 'held', command)
    assert.equal(refusal.holder.name, peer.name)
    assert.equal(refusal.holder.color, peer.color)
    assert.deepEqual((await inspect()).history, history)
    assert.deepEqual((await node(neighbour.id)).fill, neighbour.fill)
  }
  for (const [held, command, params, selection] of [
    [scope, 'arrange.bringToFront', {}, neighbour.id],
    [JSON.stringify({ type: 'page', page: ids.layer }), 'object.transform', { dx: 5, dy: 0 }, target.id],
  ]) {
    const reason = await page.evaluate(async ({ held, peer, command, params, selection }) => {
      window.devHost.setPeers([], [{ scope: held, holder: { principalId: peer.principal, name: peer.name, color: peer.color, self: false } }])
      // The agent names the object it acts on in the step's own `ids`, by its typed id.
      try { await window.devHost.connection().ai.run([{ command, params: { ...params, ids: [`shape:${selection}`] } }], false) }
      catch (error) { return error.data }
    }, { held, peer, command, params, selection })
    assert.equal(reason?.holder?.name, 'Mira', command + ' against the parent or a different member')
    assert.deepEqual((await inspect()).history, history)
  }
  await page.evaluate(() => window.devHost.setPeers([], []))
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x + 8, y + 9, { steps: 3 })
  await page.evaluate(id => window.remote('paint.setFill', { ids: [id], color: { rgb: '#19a3eb' } }), neighbour.id)
  await page.mouse.move(x + 45, y + 20, { steps: 5 })
  await page.mouse.up()
  await waitForState(s => s.selection.includes(target.id) && s.layers[0].children.find(n => n.id === target.id)?.frame.x > target.frame.x + 10, 'drag did not settle')
  assert((await node(target.id)).frame.x > target.frame.x + 10, 'the interrupted drag commits its final displacement')
  assert.equal(paintText((await node(neighbour.id)).fill), '#19a3eb')
  await page.waitForFunction(id => window.devHost.presences.at(-1)?.selection.includes(id), ids.target)
  await page.evaluate(() => window.ackLocal())
  await page.evaluate(id => window.remote('edit.delete', { ids: [id] }), target.id)
  assert(!(await inspect()).selection.includes(target.id))

  await page.evaluate(({ peer, id }) => window.devHost.setPeers([{ ...peer, selection: [id] }], []), { peer, id: ids.label })
  const textBox = await kit.locator('[data-mark="selection"]').boundingBox()
  await page.mouse.dblclick(textBox.x + textBox.width / 2, textBox.y + textBox.height / 2)
  const sink = kit.locator('textarea.kui-text-sink')
  await waitForState(s => s.typing.editing === ids.localLabel, 'double-click did not begin editing the shared text')
  await sink.evaluate(field => {
    field.dispatchEvent(new CompositionEvent('compositionstart', { data: '', bubbles: true }))
    field.value = 'zhong'
    field.dispatchEvent(new CompositionEvent('compositionupdate', { data: 'zhong', bubbles: true }))
    field.dispatchEvent(new InputEvent('input', { data: 'zhong', inputType: 'insertCompositionText', isComposing: true, bubbles: true }))
  })
  const { typing: composing } = await waitForState(s => s.typing.composing && s.typing.editing === ids.localLabel, 'marked text did not become active')
  const viewport = await page.evaluate(() => window.devHost.presences.at(-1)?.viewport)
  assert(viewport?.zoom > 0)
  await page.evaluate(id => window.remote('object.move', { ids: [id], dx: 7, dy: 0 }), neighbour.id)
  const after = (await inspect()).typing
  assert.deepEqual([after.editing, after.start, after.end, after.composing], [composing.editing, composing.start, composing.end, true])
  assert(await sink.evaluate(el => el === document.activeElement))
  await page.evaluate(id => window.remote('text.editRange', { id, start: 0, end: 0, insert: 'Z' }), ids.localLabel)
  const shifted = (await inspect()).typing
  assert.deepEqual([shifted.editing, shifted.composing, shifted.start, shifted.end], [composing.editing, true, composing.start + 1, composing.end + 1])
  assert.deepEqual(await page.evaluate(() => window.devHost.presences.at(-1)?.viewport), viewport)
  assert(await sink.evaluate(el => el === document.activeElement))
  await page.evaluate(id => window.remote('edit.delete', { ids: [id] }), ids.localLabel)
  assert.equal((await inspect()).typing.editing, null)
  assert(!(await inspect()).selection.includes(ids.localLabel))
  await page.waitForFunction(() => /delet|remov/i.test(document.querySelector('#status').textContent))
  const stamp = await page.evaluate(() => window.devHost.files.get('Sample.kvector').version)
  await kit.getByTestId('vector-save').click()
  await page.waitForFunction(stamp => window.devHost.files.get('Sample.kvector').version > stamp && window.devHost.history.kdmState('Sample.kvector') != null, stamp)
  const version = () => page.evaluate(async () => Array.from(new Uint8Array(await window.devHost.connection().kdmState.version())))
  const saved = await version()
  await page.evaluate(() => window.devHost.reload())
  assert.deepEqual(await version(), saved)
  assert.equal(await page.evaluate(async () => (await window.devHost.connection().live.export()).changes.byteLength), 0)
  assert.equal(await kit.locator('body').evaluate(() => window.openChanges), 0, 'reopening the checkpoint sends no kdmState/changed')
  const viewer = await browser.newPage({ viewport: { width: 1440, height: 1000 } })
  viewer.on('pageerror', error => console.error(which, 'read-only viewer:', error.message))
  await viewer.goto('http://127.0.0.1:' + server.httpServer.address().port + '/dev.html?role=viewer&presence=1&kdm-state=1')
  await viewer.waitForFunction(() => window.devHost?.connection()?.historyAuthors)
  assert.equal(await viewer.evaluate(() => window.devHost.connection().capabilities.includes('live-editing')), false, 'live editing requires a host offer')
  await viewer.waitForFunction(() => window.devHost.presences.some(p => p.viewport?.zoom > 0))
  await viewer.evaluate(async peer => {
    const host = window.devHost, connection = host.connection()
    const { changes, blobs } = await connection.kdmState.exportChanges(new ArrayBuffer(0))
    const mod = await import('/engine/kition_vector_kit.js')
    await mod.default()
    const drawing = mod.VectorDocument.openWithKdmState('Sample.kvector', new Uint8Array(), new Uint8Array(changes), new Uint8Array(blobs))
    const node = JSON.parse(drawing.collaborationScene()).nodes.find(n => !n.container && n.bounds?.[2] > 0 && n.bounds[3] > 0)
    drawing.free()
    host.setPeers([{ ...peer, selection: [node.id] }])
    await connection.historyAuthors.show([{ author: peer, objects: [node.id] }])
  }, peer)
  const viewerKit = viewer.frameLocator('#kit')
  const historyMark = viewerKit.locator('[data-mark="history"]').first()
  await historyMark.waitFor({ state: 'visible' })
  assert.deepEqual(await historyMark.boundingBox(), await viewerKit.locator('[data-mark="selection"]').first().boundingBox())
  assert.equal(await historyMark.evaluate(el => getComputedStyle(el).outlineColor), 'rgb(189, 71, 118)')
  await viewer.evaluate(() => window.devHost.connection().historyAuthors.clear())
  await historyMark.waitFor({ state: 'detached' })

} finally {
  await browser.close()
  await server.close()
}
