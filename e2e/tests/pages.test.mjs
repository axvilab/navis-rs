import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const pages = ['/admin', '/admin/entries', '/admin/entries/create', '/admin/entries/1/edit', '/admin/entries/_import', '/admin/samples', '/admin/samples/create', '/admin/harbors', '/admin/harbors/1/edit',
  '/admin/tasks', '/admin/stepped-entries/create', '/admin/tabbed-entries/create', '/admin/_notices',
  '/admin/trips', '/admin/trips/create', '/admin/tabbed-entries',
  '/admin/towns', '/admin/parcels/create']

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

it('the theme changes at once, and stays though the page is left at once', async ({ page, open, click, until }) => {
  await open('/admin')
  await click('.nv-avatar-button')
  await click('[data-theme-choice=dark]')
  await until(() => document.documentElement.dataset.theme === 'dark')
  // The next page may be drawn before the choice is written, but it is written.
  const theme = async () => {
    await open('/admin/harbors')
    return page.$eval('html', html => html.dataset.theme)
  }
  let now = await theme()
  for (let more = 10; now !== 'dark' && more > 0; more--) now = await theme()
  assert.equal(now, 'dark')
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

it('a block refreshes by itself, and one that failed is tried again', { allow: /^500 / }, async ({ page, open, click, until }) => {
  await open('/admin/today')
  const asked = () => Number(document.querySelector('main').innerText.match(/Asked\s+(\d+)/)?.[1])
  const before = await page.evaluate(asked)
  await page.waitForFunction(before => Number(document.querySelector('main').innerText.match(/Asked\s+(\d+)/)?.[1]) > before, { timeout: 9000 }, before)
  await until(() => /Try again|Came late/.test(document.querySelector('main').innerText))
  if (await page.evaluate(() => document.querySelector('main').innerText.includes('Try again'))) {
    await click('main [data-live-retry], main .nv-live-failed :is(a, button)')
  }
  await until(() => document.querySelector('main').innerText.includes('Came late'))
})

it('the menu folds on a wide window and stays folded', async ({ page, open, click, until }) => {
  await open('/admin')
  await click('.nv-sidebar [data-sidebar-toggle]')
  await until(() => document.documentElement.dataset.sidebar === 'collapsed')
  await open('/admin/harbors')
  assert.equal(await page.$eval('html', html => html.dataset.sidebar), 'collapsed')
})

it('the menu slides in on a phone and goes with Escape', { width: 390, height: 760 }, async ({ page, open, click, until }) => {
  await open('/admin')
  assert.equal(await page.$eval('#nv-sidebar', menu => menu.inert), true)
  await click('.nv-topbar [data-sidebar-toggle]')
  await until(() => document.documentElement.hasAttribute('data-sidebar-open') && !document.querySelector('#nv-sidebar').inert)
  await page.keyboard.press('Escape')
  await until(() => document.querySelector('#nv-sidebar').inert)
})

const top = process.env.E2E_TOP_URL

it('the menu on top leads to the pages, and none is wider than the window', async ({ page, open, click, until }) => {
  await open('/admin', top)
  assert.equal(await page.$eval('html', html => html.dataset.density), 'compact')
  await click('.nv-top-nav a[href$="/admin/harbors"]')
  await until(() => location.pathname === '/admin/harbors' && document.querySelector('.nv-top-nav [aria-current=page]')?.innerText.includes('Harbors'))
  for (const path of ['/admin/entries', '/admin/tasks', '/admin/trips/create', '/admin/samples/create']) {
    await open(path, top)
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), path)
  }
})

it('the menu on top is a drawer on a phone', { width: 390, height: 760 }, async ({ page, open, click, until }) => {
  await open('/admin', top)
  await click('.nv-topbar [data-sidebar-toggle]')
  await until(() => !document.querySelector('#nv-sidebar').inert)
  await click('#nv-sidebar a[href$="/admin/tasks"]')
  await until(() => location.pathname === '/admin/tasks')
})
