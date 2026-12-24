// The small conveniences the script gives, each by itself.
import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { it } from './browser.mjs'

it('a row is moved from the keyboard, keeps the focus, and its place is said', async ({ page, open, until }) => {
  await open('/admin/tasks')
  const titles = () => page.$$eval('tbody td[data-col=title]', cells => cells.map(cell => cell.innerText.trim()))
  const before = await titles()
  const [last, above] = [before.at(-1), before.at(-2)]
  await page.focus(`tbody tr:last-of-type [data-row-move=up]`)
  await page.keyboard.press('Enter')
  await until((last, above) => {
    const now = [...document.querySelectorAll('tbody td[data-col=title]')].map(cell => cell.innerText.trim())
    return now.indexOf(last) === now.indexOf(above) - 1
  }, last, above)
  await until(last => document.querySelector('[data-row-said]').textContent.startsWith(`${last}: `), last)
  assert.equal(await page.evaluate(() => document.activeElement.closest('[data-row-title]')?.dataset.rowTitle), last)
})

it('a notice is closed by its cross, and goes by itself', async ({ page, open, click, until }) => {
  await open('/admin')
  const notify = (title, duration) => page.evaluate((title, duration) => document.dispatchEvent(new CustomEvent('navis:notify', {
    detail: { notifications: [{ title, status: 'success', duration }] },
  })), title, duration)
  await notify('Stays', 60000)
  await click('.nv-notification-close')
  await until(() => !document.querySelector('.nv-notification'))
  // One the mouse is on waits.
  await page.mouse.move(400, 500)
  await notify('Goes', 600)
  await page.waitForSelector('.nv-notification')
  await until(() => !document.querySelector('.nv-notification'))
})

it('a request the server fails is told of, and the page stays', { allow: /^500 |status of 500|Status Error Code 500/ }, async ({ page, open, type, until }) => {
  await open('/admin/harbors')
  const rows = (await page.$$('tbody [data-select-row]')).length
  await page.setRequestInterception(true)
  page.on('request', request => request.url().includes('search=')
    ? request.respond({ status: 500, contentType: 'text/html', body: 'broken' })
    : request.continue())
  await type('#nv-search', 'Gd')
  await until(() => document.querySelector('.nv-notification')?.innerText.includes('Something went wrong'))
  assert.equal((await page.$$('tbody [data-select-row]')).length, rows)
})

it('a photo is dropped on its field, and marked to be removed later', { height: 1300 }, async ({ page, open, click, type, until }) => {
  const picture = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
  const label = (name, value) => `label:has([name="${name}"][value=${value}])`
  await open('/admin/samples/create')
  await type('[name=name]', 'Dropped')
  await type('[name=quantity]', '1')
  await type('[name=price_cents]', '1')
  await page.select('[name=kind]', 'rope')
  await click(label('shade', 'rope'))
  await click(label('way', 'rope'))
  await page.evaluate(picture => {
    const files = new DataTransfer()
    files.items.add(new File([Uint8Array.from(atob(picture), one => one.charCodeAt(0))], 'dropped.png', { type: 'image/png' }))
    const drop = document.querySelector('[data-upload-drop]')
    for (const type of ['dragenter', 'dragover', 'drop']) drop.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: files }))
  }, picture)
  await until(() => document.querySelector('[data-upload-chosen]:not([hidden])')?.innerText.includes('dropped.png'))
  await click('.nv-form-actions button[type=submit]')
  await until(() => !location.pathname.endsWith('/create'))
  await open('/admin/samples?search=Dropped')
  const edit = `/admin/samples/${await page.$eval('tbody [data-select-row]', box => box.value)}/edit`
  await open(edit)
  await click('label:has([data-upload-remove]), [data-upload-remove-label]')
  await until(() => document.querySelector('[data-upload-current].is-removed'))
  await click('.nv-form-actions button[type=submit]')
  await until(edit => location.pathname !== edit, edit)
  await open(edit)
  assert.equal(await page.$('[data-upload-current] img'), null)
})

it('files chosen are still there when the form comes back with an error', { height: 1300, allow: /^422 / }, async ({ page, open, click, type, until }) => {
  const file = join(mkdtempSync(join(tmpdir(), 'navis-kept-')), 'kept.png')
  writeFileSync(file, Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64'))
  await open('/admin/samples/create')
  await type('[name=name]', 'Kept')
  await (await page.$('input[name=photo]')).uploadFile(file)
  await click('.nv-form-actions button[type=submit]')
  await until(() => document.querySelector('.nv-field.is-invalid, .nv-field-error'))
  await until(() => document.querySelector('[data-upload-chosen]:not([hidden])')?.innerText.includes('kept.png'))
  assert.equal(await page.$eval('input[name=photo]', field => field.files.length), 1)
})

it('the density changes at once and stays', async ({ page, open, click, until }) => {
  await open('/admin')
  await click('.nv-avatar-button')
  await click('[data-density-choice=compact]')
  await until(() => document.documentElement.dataset.density === 'compact')
  await until(() => document.querySelector('[data-density-choice=compact]').getAttribute('aria-checked') === 'true')
  await page.waitForNetworkIdle({ idleTime: 200 })
  await open('/admin/harbors')
  assert.equal(await page.$eval('html', html => html.dataset.density), 'compact')
  await click('.nv-avatar-button')
  await click('[data-density-choice=comfortable]')
  await until(() => document.documentElement.dataset.density === 'comfortable')
  await page.waitForNetworkIdle({ idleTime: 200 })
})

it('the password shows and hides behind its eye', { guest: true }, async ({ page, open, click, type }) => {
  await open('/admin/login')
  await type('#nv-password', 'secret')
  const kind = () => page.$eval('#nv-password', field => field.type)
  await click('[data-password-toggle]')
  assert.equal(await kind(), 'text')
  await click('[data-password-toggle]')
  assert.equal(await kind(), 'password')
})

it('a user signs out after a question, and is a guest again', { guest: true }, async ({ page, open, click, type, until }) => {
  // A session of its own: the others go on.
  await open('/admin/login')
  await type('#nv-email', 'admin@example.com')
  await type('#nv-password', 'e2e-password')
  await Promise.all([page.waitForNavigation(), page.keyboard.press('Enter')])
  await page.goto(page.url())
  await page.evaluate(() => document.querySelector('.nv-avatar-button').click())
  await page.waitForSelector('form[action$="/logout"] button, button[form*=logout]', { visible: true })
  await page.evaluate(() => document.querySelector('form[action$="/logout"] button, button[form*=logout]').click())
  await page.waitForSelector('#nv-confirm[open]')
  await page.evaluate(() => [...document.querySelectorAll('#nv-confirm .nv-modal-footer .nv-btn')].find(one => one.dataset.variant !== 'outlined').click())
  await until(() => location.pathname === '/admin/login')
  await open('/admin/harbors')
  assert.match(page.url(), /login/)
})

it('a one-time code is typed box by box, taken back and pasted', async ({ page, open, click }) => {
  await open('/admin')
  // The component is for the application's own pages, so it is put in one here.
  await page.evaluate(() => {
    const boxes = '<input class="nv-otp-box" type="text" inputmode="numeric" maxlength="1" data-otp-box>'.repeat(6)
    document.querySelector('main').insertAdjacentHTML('afterbegin', `<fieldset class="nv-otp" data-otp><input type="hidden" name="code" data-otp-value>${boxes}</fieldset>`)
  })
  const code = () => page.$eval('[data-otp-value]', field => field.value)
  await click('[data-otp-box]')
  await page.keyboard.type('12a3')
  assert.equal(await code(), '123')
  await page.keyboard.press('Backspace')
  assert.equal(await code(), '12')
  await page.evaluate(() => {
    const data = new DataTransfer()
    data.setData('text', '987 654')
    document.querySelector('[data-otp-box]').dispatchEvent(new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }))
  })
  assert.equal(await code(), '987654')
})

it('on paper a list is its rows, dark on white in the dark theme too', { dark: true }, async ({ page, open, until }) => {
  await open('/admin/entries')
  await page.evaluate(() => { document.documentElement.dataset.theme = 'dark' })
  const button = () => page.$eval('.nv-table-tools .nv-btn', one => getComputedStyle(one).backgroundColor)
  await until(() => !document.getAnimations().some(one => one.playState === 'running'))
  assert.notEqual(await button(), 'rgb(255, 255, 255)')
  await page.emulateMediaType('print')
  const seen = selector => page.$$eval(selector, found => found.filter(one => one.getClientRects().length).length)
  for (const pressed of ['.nv-btn', '.nv-sidebar', '.nv-topbar', '.nv-actions-cell', '.nv-select-cell', '.nv-copy']) assert.equal(await seen(pressed), 0, pressed)
  assert.ok(await seen('tbody td[data-col=number]') > 10)
  const [ink, paper] = await page.evaluate(() => ['--nv-ink', '--nv-canvas'].map(name => getComputedStyle(document.documentElement).getPropertyValue(name).trim()))
  assert.deepEqual([ink, paper], ['#15232d', '#ffffff'])
})

it("a long form's buttons take one row on a phone", { width: 390, height: 760 }, async ({ page, open }) => {
  await open('/admin/samples/create')
  const tops = await page.$$eval('.nv-form-actions > .nv-btn', found => found.filter(one => one.getClientRects().length).map(one => Math.round(one.getBoundingClientRect().top)))
  assert.equal(new Set(tops).size, 1, String(tops))
  assert.equal(tops.length, 2)
})
