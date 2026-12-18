// A minimal Chrome DevTools Protocol client for the e2econn app's WebView2
// (Node's built-in WebSocket). Used only to do what a person does in the
// window — click and type through the DOM. It never calls Tauri commands.
//
// The app must have been started with
//   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>
// and `attach` refuses any target whose title is not the dev window's.

import { sleep } from './lib.mjs'

export async function attach(port, { titleIncludes = '(dev)' } = {}) {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json()
  const page = targets.find((target) => target.type === 'page' && String(target.title).includes(titleIncludes))
  if (!page) throw new Error(`no page whose title includes ${titleIncludes}: ${JSON.stringify(targets.map((t) => t.title))}`)
  const socket = new WebSocket(page.webSocketDebuggerUrl)
  await new Promise((resolve, reject) => {
    socket.onopen = resolve
    socket.onerror = () => reject(new Error('CDP socket error'))
  })
  let nextId = 1
  const pending = new Map()
  socket.onmessage = (event) => {
    const message = JSON.parse(event.data)
    if (message.id && pending.has(message.id)) {
      pending.get(message.id)(message)
      pending.delete(message.id)
    }
  }
  const send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = nextId++
      pending.set(id, resolve)
      socket.send(JSON.stringify({ id, method, params }))
    })
  const evaluate = async (expression) => {
    const reply = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
    if (reply.result?.exceptionDetails) throw new Error(`evaluate failed: ${JSON.stringify(reply.result.exceptionDetails).slice(0, 300)}`)
    return reply.result?.result?.value
  }
  return {
    title: page.title,
    evaluate,
    screenshot: async () => (await send('Page.captureScreenshot', { format: 'png' })).result?.data,
    /** Click the first element matching `selector` whose trimmed text (or aria-label) equals `text`. */
    async click(selector, text) {
      const ok = await evaluate(`(() => {
        const wanted = ${JSON.stringify(text)};
        const el = [...document.querySelectorAll(${JSON.stringify(selector)})].find(
          (node) => (node.textContent || '').trim() === wanted || node.getAttribute('aria-label') === wanted)
        if (!el) return false
        el.click()
        return true
      })()`)
      if (!ok) throw new Error(`nothing to click: ${selector} "${text}"`)
    },
    /** Type into an input the way a person does (native setter + input event, so Svelte's bind sees it). */
    async type(selector, value) {
      const ok = await evaluate(`(() => {
        const el = document.querySelector(${JSON.stringify(selector)})
        if (!el) return false
        el.focus()
        const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
        setter.call(el, ${JSON.stringify(value)})
        el.dispatchEvent(new Event('input', { bubbles: true }))
        return true
      })()`)
      if (!ok) throw new Error(`no input: ${selector}`)
    },
    async waitFor(expression, timeoutMs = 15_000) {
      const deadline = Date.now() + timeoutMs
      while (Date.now() < deadline) {
        if (await evaluate(expression)) return true
        await sleep(250)
      }
      throw new Error(`timed out waiting for ${expression}`)
    },
    close: () => socket.close(),
  }
}
