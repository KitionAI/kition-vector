import assert from 'node:assert/strict'
import test from 'node:test'
import { readFile } from 'node:fs/promises'
import init, { VectorDocument } from '../public/engine/kition_vector_kit.js'
import { paintText } from '../src/inspected.ts'

await init({ module_or_path: await readFile(new URL('../public/engine/kition_vector_kit_bg.wasm', import.meta.url)) })
const name = 'Shared.kvector'
const run = (doc, command, params) => JSON.parse(doc.execute(command, JSON.stringify(params)))
const objects = doc => JSON.parse(doc.inspect()).layers.flatMap(layer => layer.children)
/** Object `id` of `doc`, its fill as a short text (`#rrggbb`). */
const find = (doc, id) => {
  const node = objects(doc).find(node => node.id === id)
  return node && { ...node, fill: paintText(node.fill) }
}
const fill = (doc, ids, color) => run(doc, 'paint.setFill', { ids, color: { rgb: color } })
const insert = (doc, id, insert) => run(doc, 'text.editRange', { id, start: 1, end: 1, insert })
const checkpoint = doc => [doc.save(name), doc.snapshot(), doc.blobs()]

function room(t) {
  const seed = VectorDocument.create(name, 420, 320)
  t.after(() => seed.free())
  const rect = x => run(seed, 'shape.rectangle', { x, y: 50, width: 30, height: 30 }).id
  const ids = [rect(20), rect(80), rect(140)]
  const label = run(seed, 'text.add', { x: 40, y: 140, text: 'AB' }).id
  const pair = checkpoint(seed)
  const docs = []
  const history = VectorDocument.openWithKdmState(name, ...pair)
  t.after(() => history.free())
  history.startLive(0n)
  let seq = 0n
  function join(pair) {
    const doc = VectorDocument.openWithKdmState(name, ...pair)
    docs.push(doc)
    t.after(() => doc.free())
    doc.startLive(seq)
    return doc
  }
  function submit(writer) {
    const bytes = writer.exportLive()
    assert(bytes.length, 'a local edit produced an ordered batch')
    const touched = JSON.parse(history.touchedObjects([bytes]))
    assert(touched[0].length, 'the batch names its durable objects')
    seq++
    for (const peer of [...docs, history]) {
      if (peer !== writer) {
        peer.addBlobs(writer.blobs())
        peer.receiveLive(seq, bytes)
      }
    }
    writer.acceptLive(seq, bytes)
    assert.equal(writer.exportLive().length, 0)
  }
  return { a: join(pair), b: join(pair), ids, label, join, submit }
}

test('a matching native file and snapshot keep the checkpoint version and bytes', t => {
  const doc = VectorDocument.create(name, 300, 200)
  t.after(() => doc.free())
  run(doc, 'text.add', { x: 10, y: 100, text: 'Hello 🌍' })
  const pair = checkpoint(doc)
  const reopened = VectorDocument.openWithKdmState(name, ...pair)
  t.after(() => reopened.free())
  assert.deepEqual(reopened.version(), doc.version())
  assert.deepEqual(checkpoint(reopened), pair)
  reopened.startLive(7n)
  assert.equal(reopened.exportLive().length, 0)
})

test('concurrent object commands, multi-object personal undo and simultaneous Unicode typing', t => {
  const { a, b, ids, label, submit } = room(t)
  const original = ids.map(id => find(a, id).fill)
  fill(a, ids.slice(0, 2), '#ff2000')
  fill(b, ids.slice(2), '#00ccff')
  submit(a)
  submit(b)
  for (const doc of [a, b]) assert.deepEqual(ids.map(id => find(doc, id).fill), ['#ff2000', '#ff2000', '#00ccff'])
  a.undo()
  submit(a)
  assert.deepEqual(ids.map(id => find(b, id).fill), [...original.slice(0, 2), '#00ccff'])
  insert(a, label, '甲')
  insert(b, label, '🌍')
  submit(a)
  submit(b)
  for (const doc of [a, b]) assert.equal(find(doc, label).text, 'A甲🌍B')
  b.undo()
  submit(b)
  assert.equal(find(a, label).text, 'A甲B')
  assert.deepEqual(a.snapshot(), b.snapshot())
})

test('a late join edits immediately and three writers converge after a seeded soak and cold reopen', t => {
  const { a, b, ids, label, join, submit } = room(t)
  fill(a, ids, '#215580')
  submit(a)
  const late = join(checkpoint(a))
  assert.deepEqual(late.version(), a.version())
  assert.equal(late.exportLive().length, 0)
  insert(late, label, '新')
  submit(late)
  const docs = [a, b, late]
  let seed = 0x54bc12
  const roll = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0)
  for (let round = 0; round < 18; round++) {
    for (const [i, doc] of docs.entries()) {
      const n = roll()
      if (n % 3 === 0) insert(doc, label, String.fromCharCode(65 + n % 26))
      else if (n % 3 === 1) {
        run(doc, 'select.set', { ids: [ids[i]] })
        run(doc, 'object.move', { dx: 1 + n % 7, dy: -1 })
      }
      else fill(doc, [ids[i]], '#' + (n & 0xffffff).toString(16).padStart(6, '0'))
    }
    const first = roll() % docs.length
    for (let i = 0; i < docs.length; i++) submit(docs[(first + i) % docs.length])
  }
  const pair = checkpoint(a)
  for (const doc of [b, late, join(pair)]) {
    assert.deepEqual(doc.version(), a.version())
    assert.deepEqual(checkpoint(doc), pair)
    assert.equal(doc.exportLive().length, 0)
  }
})

test('simultaneous additions keep both selections and reopen to one native drawing', t => {
  const { a, b, submit, join } = room(t)
  const add = (doc, x) => run(doc, 'shape.rectangle', { x, y: 200, width: 40, height: 20 }).id
  const mine = add(a, 15), theirs = add(b, 190)
  const selected = doc => JSON.parse(doc.collaborationScene()).presence.selection
  const aSelected = selected(a), bSelected = selected(b)
  assert.equal(aSelected.length, 1)
  assert.equal(bSelected.length, 1)
  assert.notDeepEqual(aSelected, bSelected)
  submit(a)
  submit(b)
  assert.deepEqual(selected(a), aSelected)
  assert.deepEqual(selected(b), bSelected)
  assert.equal(find(a, mine).frame.x, 15)
  assert.equal(find(b, theirs).frame.x, 190)
  const saved = checkpoint(a)
  assert.deepEqual(checkpoint(b), saved)
  assert.deepEqual(checkpoint(join(saved)), saved)
})

test('a property preview survives delivery, exports only on commit, and cancels without an undo step', t => {
  const { a, b, ids, submit } = room(t)
  const history = () => JSON.parse(a.inspect()).history
  const original = find(a, ids[0]).fill
  const before = history()
  const preview = (token, color) => a.propertyPreview(token, 'paint.setFill', JSON.stringify({ ids: [ids[0]], color: { rgb: color } }))
  preview(1, '#ab4293')
  assert.equal(a.exportLive().length, 0)
  fill(b, [ids[1]], '#fb8151')
  submit(b)
  assert.equal(find(a, ids[0]).fill, '#ab4293')
  a.endPropertyPreview(1, false)
  assert.equal(find(a, ids[0]).fill, original)
  assert.equal(find(a, ids[1]).fill, '#fb8151')
  assert.deepEqual(history(), before)
  assert.equal(a.exportLive().length, 0)
  preview(2, '#21cdb1')
  preview(2, '#668391')
  a.endPropertyPreview(2, true)
  submit(a)
  assert.equal(history().length, before.length + 1)
  assert.equal(find(b, ids[0]).fill, '#668391')
})
