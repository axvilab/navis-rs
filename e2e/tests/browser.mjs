// What the tests share: a signed-in page that fails its test for any error in the browser.
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { after, test } from 'node:test'

import { measure } from '../coverage.mjs'

const puppeteer = createRequire(import.meta.url)(process.env.PUPPETEER || 'puppeteer-core')
export const address = process.env.E2E_URL

let started

// The browser and the cookies of a signed-in user, for the first test of a file that runs.
function start() {
  started ||= (async () => {
    const browser = await puppeteer.launch({
      executablePath: process.env.CHROME || '/usr/bin/google-chrome',
      headless: true,
      args: ['--hide-scrollbars', '--no-sandbox'],
    })
    const [page] = await browser.pages()
    await page.goto(`${address}/admin/login`)
    await page.type('#nv-email', 'admin@example.com')
    await page.type('#nv-password', 'e2e-password')
    await Promise.all([page.waitForNavigation(), page.keyboard.press('Enter')])
    return { browser, cookies: await browser.cookies() }
  })()
  return started
}

after(async () => {
  if (started) await (await started).browser.close()
})

// Runs `body` with a page of its own, in a window of its own: after a sign-in Chrome may show its
// own question about the password, which takes the clicks. `options.allow` is a pattern of the
// failed requests the test expects.
export function it(name, options, body = options) {
  test(name, async () => {
    const { browser, cookies } = await start()
    const context = await browser.createBrowserContext()
    if (!options.guest) await context.setCookie(...cookies)
    const page = await context.newPage()
    await page.setViewport({ width: options.width || 1280, height: options.height || 900 })
    if (options.dark) await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: 'dark' }])
    if (options.script === false) await page.setJavaScriptEnabled(false)
    page.setDefaultTimeout(7000)
    const measured = process.env.E2E_COVERAGE ? await measure(page, process.env.E2E_COVERAGE) : null
    const wrong = []
    const expected = text => options.allow?.test(text)
    page.on('pageerror', error => wrong.push(`script: ${error.message}`))
    page.on('response', answer => {
      const text = `${answer.status()} ${new URL(answer.url()).pathname}`
      if (answer.status() >= 400 && !expected(text)) wrong.push(text)
    })
    page.on('console', said => {
      // A failed request is told of above, with its address.
      if (said.type() === 'error' && !said.text().startsWith('Failed to load resource') && !expected(said.text())) wrong.push(`console: ${said.text()}`)
    })
    try {
      await body(helpers(page))
      assert.deepEqual(wrong, [], 'the browser met errors')
    } catch (error) {
      const shots = process.env.E2E_SHOTS
      if (shots) {
        mkdirSync(shots, { recursive: true })
        await page.screenshot({ path: join(shots, `${name.replace(/\W+/g, '-')}.png`) }).catch(() => {})
      }
      if (wrong.length) error.message += `\nthe browser said:\n${wrong.join('\n')}`
      throw error
    } finally {
      await measured?.()
      await context.close()
    }
  })
}

function helpers(page) {
  const open = async (path, at = address) => {
    await page.goto(at + path, { waitUntil: 'load' })
  }
  // A real click of the mouse at the middle of what `selector` shows, so it misses what is covered.
  const click = async selector => {
    const found = await page.waitForSelector(selector, { visible: true })
    // A person waits until what they click stands still.
    await found.evaluate(async element => {
      element.scrollIntoView({ block: 'center', behavior: 'instant' })
      const moving = document.getAnimations().filter(one => one.effect?.getComputedTiming().iterations !== Infinity)
      const still = Promise.allSettled(moving.map(one => one.finished))
      await Promise.race([still, new Promise(done => setTimeout(done, 1500))])
    })
    const { x, y, covered } = await found.evaluate(element => {
      const box = element.getBoundingClientRect()
      const [x, y] = [box.x + box.width / 2, box.y + box.height / 2]
      const top = document.elementFromPoint(x, y)
      const covered = top && !element.contains(top) && !top.contains(element) && !(top.closest('label')?.control === element)
      return { x, y, covered: covered ? top.outerHTML.slice(0, 120) : null }
    })
    assert.equal(covered, null, `${selector} is covered`)
    await page.mouse.click(x, y)
  }
  const type = async (selector, text) => {
    await click(selector)
    await page.keyboard.type(text)
  }
  const texts = selector => page.$$eval(selector, found => found.filter(one => one.getClientRects().length).map(one => one.innerText.trim()))
  // Waits until `check` gives something true in the page.
  const until = (check, ...args) => page.waitForFunction(check, {}, ...args)
  const value = selector => page.$eval(selector, field => field.value)
  return { page, open, click, type, texts, until, value }
}
