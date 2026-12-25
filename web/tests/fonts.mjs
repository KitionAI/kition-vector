// The fonts the kit brings (the files `resources.lock.json` lists, which `pnpm engine` lays out in
// `public/resources/`), with the built engine and no browser:
//   node tests/fonts.mjs
// Every file the engine may ask for is there, with its licence; a drawing asks only for the fonts its
// text is set in: Latin text never for a Chinese or Korean face; Korean text asks for the Korean one,
// and once the engine has it draws real glyphs, each syllable its own, not the missing-glyph box.
// Needs `pnpm engine`. Prints PASS or FAIL per step.
import crypto from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const web = fileURLToPath(new URL('..', import.meta.url))
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

const lock = JSON.parse(fs.readFileSync(path.join(web, '../resources.lock.json'), 'utf8'))
const locked = new Map(lock.files.map((file) => [file.path, file]))
/** The bytes of a file of the lock: its name in the folder is its content's. */
const read = (name) => fs.readFileSync(path.join(web, 'public/resources/fonts', `${locked.get(name).sha256}${path.extname(name)}`))
const lacks = (names) => names.filter((name) => {
  try {
    return crypto.createHash('sha256').update(read(name)).digest('hex') !== locked.get(name).sha256
  } catch {
    return true
  }
})
/** The faces the engine is set in and the font menu shows, each in the lock. */
const PACKAGE = [
  'arimo/Arimo-Italic-Variable.ttf',
  'arimo/Arimo-Variable.ttf',
  'bricolage-grotesque/BricolageGrotesque-Variable.ttf',
  'cousine/Cousine-Bold.ttf',
  'cousine/Cousine-BoldItalic.ttf',
  'cousine/Cousine-Italic.ttf',
  'cousine/Cousine-Regular.ttf',
  'droid-sans-fallback/DroidSansFallbackFull.ttf',
  'inter-static/Inter-Medium.ttf',
  'inter-static/Inter-Regular.ttf',
  'inter-static/Inter-SemiBold.ttf',
  'jetbrains-mono-static/JetBrainsMono-Regular.ttf',
  'lora/Lora-Variable.ttf',
  'ma-shan-zheng/MaShanZheng-Regular.ttf',
  'nanum-gothic/NanumGothic-Regular.ttf',
  'source-sans-3/SourceSans3-Bold.ttf',
  'source-sans-3/SourceSans3-It.ttf',
  'source-sans-3/SourceSans3-Regular.ttf',
  'source-sans-3/SourceSans3-Semibold.ttf',
  'source-serif-4/SourceSerif4-Regular.ttf',
  'tinos/Tinos-Bold.ttf',
  'tinos/Tinos-BoldItalic.ttf',
  'tinos/Tinos-Italic.ttf',
  'tinos/Tinos-Regular.ttf',
]
const unlisted = PACKAGE.filter((file) => !locked.has(`fonts/${file}`))
const absent = lacks(lock.files.map((file) => file.path))
step('every font is in the package', unlisted.length === 0 && absent.length === 0, [...unlisted, ...absent].join(', '))
const korean = 'nanum-gothic/NanumGothic-Regular.ttf'
step('Nanum Gothic comes with its licence', read(locked.get(`fonts/${korean}`).license.text).length > 0)

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_vector_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_vector_kit_bg.wasm')) })
/** The font files the engine asks for, by name; the page reads each as the lock names it. */
const FONTS = 'fonts/'
const names = (paths) => JSON.parse(paths).map((file) => {
  if (!file.startsWith(FONTS)) throw new Error(`${file} is no font`)
  return file.slice(FONTS.length)
})
const wanted = (doc) => names(doc.packageResources())
const give = (files) => files.filter((file) => engine.VectorDocument.addPackageResource(FONTS + file, new Uint8Array(read(FONTS + file)))).length
/** Gives the engine what `doc` asks for until it needs nothing new, as the editor's worker does; answers the files. */
function settle(doc) {
  const given = []
  for (let files = wanted(doc); files.length; files = wanted(doc)) {
    if (!(give(files) > 0)) throw new Error(`${files} have no face`)
    given.push(...files)
  }
  return given
}

/** A drawing that says `text`. */
function drawing(text) {
  const doc = engine.VectorDocument.create('Fonts.kvector', 400, 200)
  doc.execute('text.add', JSON.stringify({ x: 40, y: 120, text, fontSize: 72, fontFamily: 'Inter' }))
  doc.execute('edit.deselectAll', '{}')
  return doc
}
const picture = (doc) => Buffer.from(doc.render(0, 0, 1, 600, 400))
const same = (a, b) => Buffer.compare(a, b) === 0

const latin = drawing('Report')
step('the font menu lists every family, read or not', ['Lora', 'NanumGothic', 'Tinos'].every((family) => JSON.parse(latin.execute('text.fontList', '{}')).families.includes(family)))
const files = settle(latin)
step('Latin text asks for its font', files.join() === 'inter-static/Inter-Regular.ttf', files.join())
latin.refreshType()
const before = picture(latin)
step('Latin text asks for no more fonts', wanted(latin).length === 0)

const [an, nyeong] = [drawing('\uc548'), drawing('\ub155')]
const boxes = [picture(an), picture(nyeong)]
step('Korean text asks for the Korean font', wanted(an).join() === korean && wanted(nyeong).join() === korean, wanted(an).join())
step('without it each syllable is the same', same(boxes[0], boxes[1]))

step(`${korean} adds a face`, give([korean]) > 0)
for (const doc of [latin, an, nyeong]) doc.refreshType()
const glyphs = [picture(an), picture(nyeong)]
step('with it each syllable is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('Latin text looks as it did', same(picture(latin), before))
step('nothing is missing any more', [latin, an, nyeong].every((doc) => wanted(doc).length === 0))

const chinese = drawing('\u4e2d\u6587')
step('Chinese text asks for the Chinese font', settle(chinese).join() === 'droid-sans-fallback/DroidSansFallbackFull.ttf')

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
