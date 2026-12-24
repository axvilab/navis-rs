import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const pages = ['/admin', '/admin/entries', '/admin/entries/create', '/admin/entries/1/edit', '/admin/entries/import', '/admin/samples', '/admin/samples/create', '/admin/harbors', '/admin/harbors/1/edit',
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

it('the search over the panel finds a record from the keyboard', async ({ page, open, until }) => {
  await open('/admin')
  await page.keyboard.down('Control')
  await page.keyboard.press('k')
  await page.keyboard.up('Control')
  await page.keyboard.type('Odesa')
  await until(() => document.querySelector('[data-find-list]:not([hidden]) [role=option]')?.innerText.includes('Odesa'))
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await until(() => location.pathname.startsWith('/admin/harbors/2'))
})

it('the theme changes at once and stays', async ({ page, open, click, until }) => {
  await open('/admin')
  await click('.nv-avatar-button')
  await click('[data-theme-choice=dark]')
  await until(() => document.documentElement.dataset.theme === 'dark')
  await open('/admin/harbors')
  assert.equal(await page.$eval('html', html => html.dataset.theme), 'dark')
})

it('Back returns to the list as it was', async ({ page, open, click, type, until }) => {
  await open('/admin/harbors')
  await type('#nv-search', 'Rott')
  await until(() => document.querySelectorAll('tbody [data-select-row]').length === 1)
  await click('tbody td[data-col=name]')
  await until(() => /harbors\/3/.test(location.pathname))
  await page.goBack()
  await until(() => location.search.includes('search=Rott') && document.querySelectorAll('tbody [data-select-row]').length === 1)
})
