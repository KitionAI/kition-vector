// Files in and out without a browser (feature vector.editor.files):
// what is opened and placed, a paste's best flavour and the command that takes it in, a copy's
// flavours for the system clipboard, Export's parameters, the slow-job indicator, the Layers
// panel's names in Chinese; and in the built engine: every Export setting is one the engine takes,
// text as outlines leaves no <text>, PNG at 2x is twice the pixels, pasted SVG, pictures and text
// come in as one step, a drawing read from SVG saves as a .kvector, a new drawing saves as an SVG
// carrying its editing data and opens again as the same drawing. Run with `pnpm --dir web test:unit`.
import { existsSync, readFileSync } from 'node:fs'
import test from 'node:test'
import assert from 'node:assert/strict'
import { copyTypes, copiedText, dragHasFiles, dropCenters, extensionOf, fingerprint, flavourOf, formatBytes, fromBase64, importOf, isNative, isPlaceable, isSvgText, nativeName, saveNative, savesInPlace, toBase64, workspaceLink, OPEN_ACCEPT, PLACE_ACCEPT } from './files.ts'
import { FORMAT_LABELS, PICTURE_TYPES, answerSize, base64Size, defaultParams, exportScopes, exportedFilesOf, previewParams, scopeParams } from './exportOptions.ts'
import { Busy } from './busy.ts'
import { explainError } from './errors.ts'
import { shownName } from '../layers/tree.ts'
import { CATALOGS, PHRASES } from '../strings.ts'

test('what File › Open… and Place… offer, and which drops are placed', () => {
  for (const extension of ['.kvector', '.svg', '.pdf', '.eps', '.ai']) assert.ok(OPEN_ACCEPT.includes(extension), extension)
  for (const extension of ['.png', '.jpg', '.svg', '.pdf', '.kvector']) assert.ok(PLACE_ACCEPT.includes(extension), extension)
  assert.ok(isPlaceable({ name: 'shot', type: 'image/png' }))
  assert.ok(isPlaceable({ name: 'Logo.SVG' }))
  assert.ok(!isPlaceable({ name: 'notes.docx', type: 'application/msword' }))
  assert.ok(dragHasFiles(['text/plain', 'Files']) && !dragHasFiles(['text/plain']) && !dragHasFiles(null))
  assert.deepEqual(dropCenters({ x: 10.4, y: 20 }, 3), [[10, 20], [34, 44], [58, 68]])
  assert.equal(extensionOf('a/b.Kvector'), 'kvector')
})

test('a drawing read from another format saves as a .kvector beside it, never over it', () => {
  assert.ok(isNative('brand/Logo.kvector') && !isNative('Poster.svg'))
  assert.equal(nativeName('brand/Poster.svg'), 'brand/Poster.kvector')
  assert.equal(nativeName('Scan.final.pdf'), 'Scan.final.kvector')
  assert.equal(explainError(new Error('saving as .svg is an export; save the drawing as .kvector')).key, 'error.saveAsExport')
})

test('a drawing whose own file is an SVG with its editing data saves over it; one read from another SVG does not', () => {
  assert.ok(savesInPlace('brand/Logo.kvector', 'kvector') && savesInPlace('brand/Logo.svg', 'svg'))
  assert.ok(!savesInPlace('Poster.svg', 'kvector') && !savesInPlace('Poster.svg', null), 'an SVG read as artwork saves as a .kvector beside it')
  assert.ok(!savesInPlace('Scan.pdf', 'svg') && !savesInPlace('Scan.pdf', 'kvector'))
})

test('Save on a drawing read from another format goes on in the .kvector it wrote (regressions/issue-foreign-svg-save)', async () => {
  const files = new Map([['brand/Badge.svg', 'svg'], ['brand/Badge.kvector', 'an older drawing']])
  const opened = []
  let revision = 7
  const host = (more = {}) => ({
    path: 'brand/Badge.svg',
    revision: () => revision,
    bytes: async () => new Uint8Array([80, 75]),
    // As the host writes an export: at a free name.
    write: async (path, bytes) => {
      const free = files.has(path) ? path.replace('.kvector', ' 2.kvector') : path
      files.set(free, bytes)
      return free
    },
    goOn: async (path) => opened.push(path),
    ...more,
  })
  assert.deepEqual(await saveNative(host()), { path: 'brand/Badge 2.kvector', moved: true })
  assert.deepEqual(opened, ['brand/Badge 2.kvector'], 'the file written, at the name the host gave it')
  assert.deepEqual([files.get('brand/Badge.svg'), files.get('brand/Badge.kvector')], ['svg', 'an older drawing'], 'nothing is written over')

  // Edited while it was written: the new file lacks that edit, so the drawing stays open.
  const during = await saveNative(host({ bytes: async () => { revision += 1; return new Uint8Array([80, 75]) } }))
  assert.equal(during.moved, false)
  // A host that opens no files, one that refuses, and a save the person cancelled.
  assert.equal((await saveNative(host({ goOn: null }))).moved, false)
  assert.equal((await saveNative(host({ goOn: async () => { throw new Error('refused') } }))).moved, false)
  assert.equal(await saveNative(host({ bytes: async () => null, write: async () => assert.fail('written') })), null)
  assert.equal(opened.length, 1)
})

test('a file is opened by its place in the workspace, not in the open drawing\'s folder', () => {
  assert.deepEqual(workspaceLink('brand/Badge.kvector'), { path: '/brand/Badge.kvector' })
  assert.deepEqual(workspaceLink('/Badge.kvector'), { path: '/Badge.kvector' })
})

test('a paste takes the best flavour: SVG, then PDF, then a picture, then text', () => {
  const svg = '<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg"><rect width="4" height="4"/></svg>'
  assert.ok(isSvgText(svg) && isSvgText('  <svg viewBox="0 0 1 1"></svg>') && !isSvgText('a <svg> in a sentence'))
  const center = [100, 50]
  assert.equal(importOf({ svg, text: svg }, center).command, 'clipboard.importSvg')
  assert.deepEqual(importOf({ svg }, center).params, { svg, center })
  assert.equal(importOf({ pdf: new Uint8Array([37, 80]), text: 'x' }, center).command, 'clipboard.importPdf')
  const picture = importOf({ image: { bytes: new Uint8Array([1, 2, 3]), type: 'image/png' }, text: 'shot' }, center)
  assert.deepEqual([picture.command, picture.params.mime, picture.params.dataBase64], ['clipboard.importImage', 'image/png', 'AQID'])
  assert.deepEqual(importOf({ text: 'Hello\r\nworld' }, center), { command: 'clipboard.importText', params: { text: 'Hello\nworld', center } })
  assert.equal(importOf({ text: '   ' }, center), null)
  assert.equal(importOf({}, center), null)
})

test("a copy goes onto the system clipboard as SVG, text and PNG, and is known again", async () => {
  const copied = { svg: '<svg/>', text: null, png: new Uint8Array([137, 80]) }
  assert.deepEqual(copyTypes(() => true), ['image/svg+xml', 'text/plain', 'image/png'])
  assert.deepEqual(copyTypes((type) => type !== 'image/svg+xml'), ['text/plain', 'image/png'])
  assert.equal(await flavourOf('text/plain', copied).text(), '<svg/>', 'vector apps paste SVG markup as text')
  assert.equal(await flavourOf('text/plain', { ...copied, text: 'Kition' }).text(), 'Kition', "a type-only copy's words")
  assert.equal(flavourOf('image/png', { ...copied, png: null }), null)
  assert.equal(copiedText({ ...copied, text: 'Kition' }), 'Kition')
  assert.equal(fingerprint('<svg/>'), fingerprint('<svg/>'))
  assert.notEqual(fingerprint('<svg/>'), fingerprint('<svg />'))
  assert.deepEqual([...fromBase64(toBase64(new Uint8Array([0, 255, 7])))], [0, 255, 7])
  assert.equal(formatBytes(812), '812 B')
  assert.equal(formatBytes(14_540), '14.2 KB')
})

test("Export's scopes and the parameters each adds, per format", () => {
  const labels = { all: 'All artboards', current: 'Artboard 1', range: 'Artboards', selection: 'Selection', document: 'Whole drawing' }
  const scopes = exportScopes(['svg', 'pdf', 'png', 'txt', 'ai'], labels, false)
  const offered = (format) => scopes.filter((scope) => scope.formats.includes(format)).map((scope) => scope.id)
  assert.deepEqual(offered('png'), ['all', 'current', 'range', 'selection'])
  assert.deepEqual(offered('txt'), ['document', 'selection'], 'text and .ai take no artboards')
  assert.ok(scopes.filter((scope) => scope.id === 'selection').every((scope) => scope.disabled), 'no selection: its scope is off')
  assert.ok(scopes.find((scope) => scope.id === 'range').range)
  const at = { current: 1, selection: [7] }
  assert.deepEqual(scopeParams('all', 'png', at), { pages: 'all' })
  assert.deepEqual(scopeParams('current', 'svg', at), { pages: '2' })
  assert.deepEqual(scopeParams('selection', 'jpg', at), { ids: [7], useArtboards: false }, 'the selection cropped to its art')
  assert.deepEqual(scopeParams('selection', 'txt', at), { ids: [7] })
  assert.deepEqual(scopeParams('document', 'ai', at), {})
  assert.deepEqual(previewParams({ format: 'pdf', pages: '1' }, 640), { format: 'png', pages: '1', scale: 0.5, background: 'transparent' })
  assert.deepEqual(previewParams({ format: 'eps', pages: '3-4' }, 640).pages, '3', 'the first page of what is exported')
  assert.deepEqual(previewParams({ format: 'dxf', ids: [7], useArtboards: false }, 640), { format: 'png', ids: [7], useArtboards: false, scale: 0.5, background: 'transparent' })
  assert.equal(previewParams({ format: 'txt' }, 640), null, 'text has no picture')
  const own = { format: 'svg', pages: 'all' }
  assert.equal(previewParams(own, 640), own, 'a format the browser shows is its own preview')
  assert.equal(PICTURE_TYPES.svg, 'image/svg+xml')
  assert.equal(PICTURE_TYPES.pdf, undefined)
  assert.equal(FORMAT_LABELS.jpg, 'JPEG')
  assert.equal(base64Size('QUJD'), 3)
  assert.equal(base64Size('QUI='), 2)
  assert.deepEqual(answerSize({ dataBase64: 'QUJD', files: [{ dataBase64: 'QUJD' }, { dataBase64: 'QUI=' }] }), { files: 2, bytes: 5 })
})

test('the files of an export are named after the drawing, an artboard or an object each', () => {
  const doc = { name: 'Logo.kvector', path: 'brand/Logo.kvector' }
  const one = exportedFilesOf({ dataBase64: 'QUJD' }, doc, 'svg')
  assert.deepEqual(one.map((file) => file.name), ['Logo.svg'])
  const several = { dataBase64: 'QUJD', files: [{ name: 'Logo-Icon.png', dataBase64: 'QUJD' }, { name: 'Logo-Banner.png', dataBase64: 'QUI=' }] }
  assert.deepEqual(exportedFilesOf(several, doc, 'png').map((file) => file.name), ['Logo - Icon.png', 'Logo - Banner.png'])
  assert.deepEqual(exportedFilesOf(several, doc, 'png', ['Icon 1', 'Banner wide']).map((file) => file.name), ['Logo - Icon 1.png', 'Logo - Banner wide.png'], 'every artboard: their names as they are')
  assert.deepEqual(exportedFilesOf(several, { name: 'Review.kvector', path: 'brand/Review.kvector', title: 'Logo' }, 'png').map((file) => file.name), ['Review - Icon.png', 'Review - Banner.png'])
  const linked = exportedFilesOf({ dataBase64: 'QUJD', linked: [{ name: 'brand/photo.png', dataBase64: 'QUI=' }] }, doc, 'svg')
  assert.deepEqual(linked.map((file) => file.name), ['Logo.svg', 'photo.png'])
  const schema = { scale: { default: 1, description: 'Formats: png, jpg. Pixels per point.' }, dpi: { default: 72, description: 'Formats: png, jpg.' }, decimals: { default: 3, description: 'Formats: svg.' }, acknowledgeLoss: { default: false } }
  assert.deepEqual(defaultParams(schema, 'png', (name) => name !== 'acknowledgeLoss'), { scale: 1 }, 'dpi is the scale row')
  assert.deepEqual(defaultParams(schema, 'svg', (name) => name !== 'acknowledgeLoss'), { decimals: 3 })
})

test('a slow job shows after half a second, and Cancel drops its result', () => {
  let now = 0
  const tasks = []
  const clock = { now: () => now, schedule: (task) => tasks.push(task), unschedule: () => undefined }
  const busy = new Busy(clock)
  const quick = busy.begin('Exporting')
  assert.equal(busy.end(quick), false)
  const slow = busy.begin('Placing')
  now = 600
  for (const task of tasks.splice(0)) task()
  assert.equal(busy.current?.label, 'Placing')
  assert.ok(busy.cancel())
  assert.equal(busy.current, null)
  assert.equal(busy.end(slow), true, 'its result is dropped')
})

test("the Layers panel's made-up names are shown in the person's language", () => {
  const zh = (english) => ({ Path: '路径', Layer: '图层', Group: '编组' })[english] ?? english
  assert.equal(shownName('<Path>', 'Path', zh), '<路径>')
  assert.equal(shownName('Layer 3', 'Layer', zh), '图层 3')
  assert.equal(shownName('<Path>', 'Group', zh), '<Path>', 'a name someone typed stays')
  assert.equal(shownName('Logo', 'Path', zh), 'Logo')
  assert.equal(PHRASES['zh-CN'].Shaper, '塑形', 'Object › Shaper has its Chinese')
  for (const key of ['file.openMenu', 'file.placeMenu', 'exportOutlineText', 'drop.place', 'clipboard.copyLocal', 'busy.export', 'error.saveAsExport']) assert.ok(CATALOGS['zh-CN'][key] && CATALOGS['en-US'][key], key)
})

// On the built web engine.
const engineDir = new URL('../../public/engine/', import.meta.url)
const sdk = existsSync(new URL('kition_vector_kit_bg.wasm', engineDir))
  ? await (async () => {
      const module = await import(new URL('kition_vector_kit.js', engineDir).href)
      module.initSync({ module: readFileSync(new URL('kition_vector_kit_bg.wasm', engineDir)) })
      return module
    })()
  : null
const skip = sdk ? false : 'the web engine is not built'
const sample = readFileSync(new URL('../../public/sample/Sample.kvector', import.meta.url))
const drawing = () => {
  const doc = sdk.VectorDocument.open('Sample.kvector', sample)
  const execute = (command, params = {}) => JSON.parse(doc.execute(command, JSON.stringify(params)) || 'null')
  const history = () => JSON.parse(doc.inspect()).history.length
  return { doc, execute, history }
}
const pngSize = (bytes) => [((bytes[16] << 24) | (bytes[17] << 16) | (bytes[18] << 8) | bytes[19]) >>> 0, ((bytes[20] << 24) | (bytes[21] << 16) | (bytes[22] << 8) | bytes[23]) >>> 0]

test('every Export setting is one the engine takes', { skip }, () => {
  const { doc, execute } = drawing()
  execute('text.add', { x: 40, y: 40, text: 'Kition' })
  execute('edit.selectAll')
  const selection = JSON.parse(doc.inspect()).selection
  const schema = JSON.parse(doc.commands()).find((command) => command.id === 'file.export').schema
  const manifest = JSON.parse(readFileSync(new URL('../../../kit.json', import.meta.url), 'utf8'))
  // What the dialog sends when the person changes nothing: the defaults of the fields it shows.
  const shown = (name) => !['acknowledgeLoss', 'useArtboards', 'perObject'].includes(name)
  const formats = manifest.exports.map((entry) => entry.extension)
  const scopes = exportScopes(formats, { all: '', current: '', range: '', selection: '', document: '' }, true)
  for (const format of formats) {
    for (const scope of scopes.filter((row) => row.formats.includes(format))) {
      const params = { format, ...scopeParams(scope.id, format, { current: 0, selection }), ...defaultParams(schema, format, shown) }
      if (scope.range) params.pages = '1'
      const answer = execute('file.export', params)
      assert.ok(answer.dataBase64 && base64Size(answer.dataBase64) > 0, `${format} ${scope.id}`)
      const picture = previewParams(params, 800, 320)
      if (picture && picture !== params) assert.ok(execute('file.export', picture).dataBase64, `${format} ${scope.id} preview`)
    }
  }
})

test('SVG with text as outlines has no <text>; PNG at 2x has twice the pixels', { skip }, () => {
  const { execute } = drawing()
  execute('text.add', { x: 40, y: 40, text: 'Kition' })
  const svg = (outlineText) => new TextDecoder().decode(fromBase64(execute('file.export', { format: 'svg', pages: 'all', outlineText }).dataBase64))
  assert.ok(svg(false).includes('<text'))
  assert.ok(!svg(true).includes('<text') && svg(true).includes('<path'))
  const size = (scale) => pngSize(fromBase64(execute('file.export', { format: 'png', pages: '1', scale }).dataBase64))
  const [one, two] = [size(1), size(2)]
  assert.deepEqual(two, [one[0] * 2, one[1] * 2])
})

test('SVG markup, a picture and text from the clipboard come in as one step each', { skip }, () => {
  const { execute, history } = drawing()
  const take = (pasted) => {
    const taken = importOf(pasted, [200, 150])
    const before = history()
    execute(taken.command, taken.params)
    assert.equal(history(), before, 'loading the clipboard is no step')
    const answer = execute('edit.pasteInPlace')
    assert.equal(history(), before + 1)
    return answer.ids
  }
  assert.equal(take({ svg: '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>' }).length, 1)
  execute('edit.deselectAll')
  const square = fromBase64('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC')
  assert.equal(take({ image: { bytes: square, type: 'image/png' } }).length, 1)
  assert.equal(take({ text: '你好' }).length, 1)
})

test('a drawing read from SVG is saved as a .kvector (its own Save refuses to write over the SVG)', { skip }, () => {
  const { execute } = drawing()
  const svg = execute('file.export', { format: 'svg' }).dataBase64
  const read = sdk.VectorDocument.open('Poster.svg', fromBase64(svg))
  assert.throws(() => read.save(), /saving as \.svg is an export/)
  const native = JSON.parse(read.execute('file.serialize', JSON.stringify({ format: 'kvector' })))
  const again = sdk.VectorDocument.open(nativeName('Poster.svg'), fromBase64(native.dataBase64))
  assert.equal(JSON.parse(again.inspect()).artboards.length, 1)

  const renamed = sdk.VectorDocument.open('brand/Logo.kvector', sample)
  try {
    const copy = JSON.parse(renamed.execute('file.saveCopy', '{}'))
    assert.equal(copy.name, 'Logo copy.kvector')
    // The copy is the same drawing: it opens with the sample's layers and keeps the title the
    // sample stores (the copy's name is the file's, not the drawing's).
    const reopened = sdk.VectorDocument.open(copy.name, Buffer.from(copy.dataBase64, 'base64'))
    try {
      assert.equal(JSON.parse(reopened.execute('file.properties', '{}')).metadata.title, 'Sample')
      assert.deepEqual(JSON.parse(reopened.inspect()).layers.map((layer) => layer.name), JSON.parse(renamed.inspect()).layers.map((layer) => layer.name))
    } finally {
      reopened.free()
    }
  } finally {
    renamed.free()
  }
})

test('a new drawing saves as an SVG carrying its editing data, which opens again as the same drawing', { skip }, () => {
  const made = sdk.VectorDocument.create('Untitled vector.svg', 400, 300)
  try {
    made.execute('shape.rectangle', JSON.stringify({ x: 10, y: 10, width: 50, height: 30 }))
    made.execute('text.add', JSON.stringify({ x: 40, y: 120, text: 'Kition' }))
    const ownFormat = (doc) => JSON.parse(doc.execute('file.formatOptions', '{}')).id
    assert.equal(ownFormat(made), 'svg')
    assert.ok(savesInPlace('Untitled vector.svg', ownFormat(made)))
    const bytes = made.save()
    const text = new TextDecoder().decode(bytes)
    assert.ok(text.includes('<svg') && text.includes('urn:kition-vector:editing'), 'an SVG carrying the drawing')
    const again = sdk.VectorDocument.open('Untitled vector.svg', bytes)
    try {
      const shapes = (doc) => JSON.parse(doc.inspect()).layers.flatMap((layer) => layer.children ?? []).map((node) => ({ kind: node.kind, live: node.live, frame: node.frame }))
      assert.deepEqual(shapes(again), shapes(made))
      assert.equal(ownFormat(again), 'svg')
      assert.deepEqual([...again.save()], [...bytes], 'saved again unchanged, the same bytes')
    } finally {
      again.free()
    }
  } finally {
    made.free()
  }
})
