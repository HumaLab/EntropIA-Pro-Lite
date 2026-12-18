// The one pairing, through the app's own screen, done by clicking the DOM of
// the e2econn dev window over the WebView2 debugging port (what a person does):
// Ajustes → Asistentes → «Permitir asistentes externos» on → name → «Conectar».
//
//   E2E_CDP_PORT   the port the app was launched with
//                  (WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>)
//
// It never presses the one-click «Conectar <asistente>» buttons (those write
// into the real agent configs) and never calls a Tauri command. Prints the new
// client id as `CLIENT_ID=cl_…`.

import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { attach } from './cdp.mjs'
import { sleep } from './lib.mjs'

const port = Number(process.env.E2E_CDP_PORT || 9333)
const name = process.env.E2E_CLIENT_NAME || 'e2e'
const page = await attach(port)
console.log(`attached to "${page.title}"`)

await page.click('button', 'Abrir configuración')
await sleep(800)
await page.click('button', 'Asistentes')
await page.waitFor(`!!document.querySelector('.assistants-tab input[role=switch]')`)

const enabled = () => page.evaluate(`document.querySelector('.assistants-tab input[role=switch]').checked`)
if (!(await enabled())) {
  await page.evaluate(`document.querySelector('.assistants-tab input[role=switch]').click()`)
  await page.waitFor(`document.querySelector('.assistants-tab input[role=switch]').checked`)
}
await page.waitFor(`!document.querySelector('.assistants-tab input[type=text]').disabled`)
await page.type('.assistants-tab input[type=text]', name)
await page.waitFor(`[...document.querySelectorAll('.assistants-tab button')].some(b => b.textContent.trim() === 'Conectar' && !b.disabled)`)
await page.click('.assistants-tab button', 'Conectar')
await page.waitFor(`!!document.querySelector('[data-testid=assistants-client-id]')`)

const clientId = (await page.evaluate(`document.querySelector('[data-testid=assistants-client-id]').textContent`)).trim()
const state = await page.evaluate(`document.querySelector('.assistants-tab').innerText.slice(0, 1200)`)
console.log(`CLIENT_ID=${clientId}`)
console.log('--- screen text after Conectar ---')
console.log(state)
const shot = await page.screenshot()
if (shot) {
  const file = path.join(os.tmpdir(), `entropia-e2e-paired-${clientId}.png`)
  fs.writeFileSync(file, Buffer.from(shot, 'base64'))
  console.log(`screenshot: ${file}`)
}
page.close()
