// The shared editor test of KitCommon 1.0 on the sample drawing, through the development host:
// the export button and dialog with every format of `exports`, the File menu's order, the command
// palette, the comments button, find and the zoom control (keys a command of the kit holds pass as
// ceded, CM-T4: Cmd+Alt+M is Make with Mesh…).
// node tests/common.mjs [chromium|webkit]
import { chromium, webkit } from 'playwright'
import { createServer } from 'vite'
import { runCommonSmoke } from '@kition/sdk/dev-host/common-smoke'
import manifest from '../../kit.json' with { type: 'json' }

await runCommonSmoke({
  kit: manifest.id,
  config: new URL('../vite.config.ts', import.meta.url).pathname,
  browser: process.argv[2] === 'webkit' ? webkit : chromium,
  createServer,
  expect: { exports: manifest.exports.length, comments: true, find: true, zoom: true },
})
