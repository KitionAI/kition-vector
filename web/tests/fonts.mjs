// The fonts the editor gives its engine once a drawing's text needs them (src/lazyFonts.ts), with the
// built engine and no browser:
//   node tests/fonts.mjs
// Every one is in the package with its licence and in the font menu's manifest; Latin text never asks
// for them; Korean text does, and once the engine has them it draws real glyphs, each syllable its own,
// not the missing-glyph box. Needs `pnpm engine`. Prints PASS or FAIL per step.
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { LAZY_FONTS } from '../src/lazyFonts.ts'

const web = fileURLToPath(new URL('..', import.meta.url))
const fonts = path.join(web, 'public/fonts')
const engineDir = path.join(web, 'public/engine')
let failed = 0
const step = (what, ok, detail = '') => {
  if (!ok) failed += 1
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${what}${detail ? ` (${detail})` : ''}`)
}

const absent = LAZY_FONTS.filter((file) => !fs.existsSync(path.join(fonts, file)))
step('every lazy font is in the package', absent.length === 0, absent.join(', '))
step('Nanum Gothic comes last, with its licence', LAZY_FONTS.at(-1) === 'nanum-gothic/NanumGothic-Regular.ttf' && fs.existsSync(path.join(fonts, 'nanum-gothic/OFL.txt')))
const manifest = fs.readFileSync(path.join(fonts, 'manifest.txt'), 'utf8')
step('the font menu lists it', manifest.split('\n').some((line) => line.startsWith('NanumGothic | Regular | ')))

const engine = await import(pathToFileURL(path.join(engineDir, 'kition_vector_kit.js')).href)
await engine.default({ module_or_path: fs.readFileSync(path.join(engineDir, 'kition_vector_kit_bg.wasm')) })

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
const before = picture(latin)
step('Latin text asks for no more fonts', engine.wantsFonts() === false)

const [an, nyeong] = [drawing('\uc548'), drawing('\ub155')]
const boxes = [picture(an), picture(nyeong)]
step('Korean text asks for them', engine.wantsFonts() === true)
step('without them each syllable is the same box', same(boxes[0], boxes[1]))

for (const file of LAZY_FONTS) step(`${file} adds a face`, engine.addFont(fs.readFileSync(path.join(fonts, file))) > 0)
for (const doc of [latin, an, nyeong]) doc.refreshType()
const glyphs = [picture(an), picture(nyeong)]
step('with them each syllable is its own glyph', !same(glyphs[0], glyphs[1]) && !same(glyphs[0], boxes[0]) && !same(glyphs[1], boxes[1]))
step('Latin text looks as it did', same(picture(latin), before))
step('nothing is missing any more', engine.wantsFonts() === false)

if (failed) {
  console.log(`${failed} failed`)
  process.exit(1)
}
