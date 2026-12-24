import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const pages = ['/admin', '/admin/entries', '/admin/entries/create', '/admin/entries/1/edit', '/admin/samples', '/admin/samples/create', '/admin/harbors', '/admin/harbors/1/edit',
  '/admin/tasks', '/admin/stepped-entries/create', '/admin/tabbed-entries/create', '/admin/_notices']

for (const [name, options] of Object.entries({
  'a wide window': {},
  'a phone': { width: 390, height: 800 },
  'a phone in the dark': { width: 390, height: 800, dark: true },
  'a wide window without the script': { script: false },
})) {
  it(`every page opens in ${name}, and none is wider than it`, options, async ({ page, open }) => {
    for (const path of pages) {
      await open(path)
      assert.ok(await page.$('main'), `${path} has no content`)
      const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
      assert.ok(over <= 0, `${path} is ${over}px wider than the window`)
    }
  })
}

it('a guest is sent to sign in, and a wrong password is refused', { guest: true, allow: /^422 / }, async ({ page, open, type }) => {
  await open('/admin/entries')
  assert.match(page.url(), /\/admin\/login/)
  await type('#nv-email', 'admin@example.com')
  await type('#nv-password', 'wrong')
  await page.keyboard.press('Enter')
  await page.waitForSelector('.nv-field-error, .nv-callout', { visible: true })
  assert.match(page.url(), /\/admin\/login/)
})
