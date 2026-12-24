import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const list = '/admin/tasks'
const rowOf = title => `tbody tr:has([data-row-title="${title}"])`
const shows = (selector, text) => [(selector, text) => [...document.querySelectorAll(selector)].some(one => one.innerText.includes(text)), selector, text]
const notice = text => shows('.nv-notification', text)

// Opens the menu of a row and presses one of its items.
async function choose({ page, click }, title, item) {
  await click(`${rowOf(title)} [data-trailing] [data-dropdown-trigger]`)
  const items = await page.$$(`${rowOf(title)} [role=menuitem]`)
  for (const one of items) {
    if ((await one.evaluate(found => found.innerText.trim())) === item) return one.click()
  }
  throw new Error(`${title} has no ${item}`)
}

it('an action asks first, and Cancel does nothing', async on => {
  const { page, open, click, until } = on
  await open(list)
  await choose(on, 'Paint', 'Finish')
  await until(...shows('#nv-confirm[open]', 'Finish Paint?'))
  await page.keyboard.press('Escape')
  await until(() => !document.querySelector('#nv-confirm[open]'))
  await choose(on, 'Paint', 'Finish')
  await page.waitForSelector('#nv-confirm[open]')
  await click('#nv-confirm [data-confirm-accept], #nv-confirm .nv-btn[type=submit], #nv-confirm .nv-modal-footer .nv-btn:not([data-variant=outlined])')
  await until(...notice('Finished'))
})

it('an action with a form checks it and runs', { allow: /^422 / }, async on => {
  const { page, open, click, type, until } = on
  await open(list)
  await choose(on, 'Weld', 'Rename')
  await page.waitForSelector('dialog[open] [name=title]', { visible: true })
  await type('dialog[open] [name=title]', 'Weld the hull')
  await click('dialog[open] .nv-btn[type=submit]')
  await until(...notice('Renamed'))
  await until(...shows('tbody', 'Weld the hull'))
  assert.equal(await page.$('dialog[open]'), null)
})

it('the selected rows are finished together', async on => {
  const { page, open, click, until } = on
  await open(list)
  await click(`${rowOf('Sweep')} [data-select-row]`)
  await click(`${rowOf('Load')} [data-select-row]`)
  await click('.nv-bulk [formaction$="/bulk/finish-all"]')
  await until(...notice('All finished'))
  await page.reload()
  assert.equal(await page.$$eval('[data-select-row]:checked', boxes => boxes.length), 0)
})

it('a record is deleted after a question', async on => {
  const { page, open, click, until } = on
  await open(list)
  await choose(on, 'Tar', 'Delete')
  await until(...shows('#nv-confirm[open]', 'Delete Tar?'))
  await click('#nv-confirm [data-confirm-accept], #nv-confirm .nv-btn[type=submit], #nv-confirm .nv-modal-footer .nv-btn:not([data-variant=outlined])')
  await until(() => !document.querySelector('[data-row-title="Tar"]'))
})

it('a record is made in a window and changed in a drawer', async on => {
  const { page, open, click, type, until } = on
  await open(list)
  await click('.nv-page-header .nv-btn')
  await page.waitForSelector('dialog[open] [name=title]', { visible: true })
  await type('dialog[open] [name=title]', 'Anchor')
  await page.select('dialog[open] [name=harbor_id]', '1')
  await click('dialog[open] .nv-btn[type=submit]')
  await until(...shows('tbody', 'Anchor'))
  await choose(on, 'Anchor', 'Edit')
  await page.waitForSelector('dialog[open] [name=title]', { visible: true })
  await type('dialog[open] [name=title]', ' two')
  // Something is changed, so it asks before it goes.
  await page.keyboard.press('Escape')
  await page.waitForSelector('#nv-confirm[open]')
  await page.keyboard.press('Escape')
  await until(() => !document.querySelector('#nv-confirm[open]'))
  await click('dialog[open] .nv-form-actions .nv-btn[type=submit]')
  await until(() => !document.querySelector('dialog[open]'))
  await until(...shows('tbody', 'two'))
})

it('a row is dragged to another place and stays there', async ({ page, open, until, texts }) => {
  await open(list)
  const titles = () => texts('tbody td[data-col=title]')
  const before = await titles()
  const [from, to] = await Promise.all([1, 3].map(at => page.$eval(`tbody tr:nth-child(${at}) [data-row-grip]`, grip => {
    const box = grip.getBoundingClientRect()
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  })))
  const saved = page.waitForResponse(answer => answer.url().endsWith('/_move'))
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(from.x, from.y + 12, { steps: 3 })
  await page.mouse.move(to.x, to.y + 8, { steps: 8 })
  await page.mouse.up()
  await saved
  const wanted = [before[1], before[2], before[0]]
  await until(wanted => [...document.querySelectorAll('tbody td[data-col=title]')].slice(0, 3).every((cell, at) => cell.innerText.trim() === wanted[at]), wanted)
  await page.reload()
  assert.deepEqual((await titles()).slice(0, 3), wanted)
})

it('a notice kept for the user waits in the bell', async on => {
  const { page, open, click, until } = on
  await open(list)
  await choose(on, 'Moor', 'Remind me')
  await until(...notice('Kept in the bell'))
  // Other tests keep notices for the same user meanwhile.
  await until(() => Number(document.querySelector('[data-bell-count]').innerText) > 0)
  // The notice is still there, and doesn't cover the bell.
  await click('.nv-bell-button')
  await until(...shows('.nv-bell-item', 'Remember Moor'))
  assert.ok(await page.$('.nv-bell-item strong'), 'Markdown is drawn')
  await page.evaluate(() => { [...document.querySelectorAll('.nv-bell-item')].find(one => one.innerText.includes('Remember Moor')).id = 'moor' })
  await click('#moor .nv-bell-dot')
  await until(() => [...document.querySelectorAll('.nv-bell-item')].find(one => one.innerText.includes('Remember Moor'))?.classList.contains('is-read'))
  assert.equal(await page.$eval('.nv-bell details', bell => bell.open), true)
})

it("a harbor's tasks are searched and added under its form", async ({ page, open, click, type, until }) => {
  await open('/admin/harbors/1/edit')
  await type('.nv-related-area input[type=search], .nv-related-area .nv-search-form input:not([type=hidden])', 'Scrub')
  await until(() => document.querySelectorAll('.nv-related-area tbody tr:has([data-select-row])').length === 1)
  await click('.nv-related-area a.nv-btn[href*="/tasks/create"]')
  await page.waitForSelector('dialog[open] [name=title]', { visible: true })
  await type('dialog[open] [name=title]', 'Scrub again')
  await click('dialog[open] .nv-btn[type=submit]')
  await until(...shows('.nv-related-area tbody', 'Scrub again'))
  assert.match(page.url(), /harbors\/1\/edit/)
})

it('a step is checked before the next, and keeps what was typed', { allow: /^422 / }, async ({ page, open, click, type, until, value }) => {
  await open('/admin/stepped-entries/create')
  await click('.nv-form-step.is-active [data-step-next]')
  await until(() => document.querySelector('.nv-form-step.is-active .nv-field-error')?.innerText || document.querySelector('[name=number]').matches(':invalid'))
  assert.equal(await page.$eval('[name=quantity]', field => field.getClientRects().length > 0), false)
  await type('[name=number]', 'S-1')
  await page.select('[name=kind]', 'rope')
  await click('.nv-form-step.is-active [data-step-next]')
  await page.waitForSelector('[name=quantity]', { visible: true })
  await type('[name=quantity]', '7')
  await click('.nv-form-step.is-active [data-step-back]')
  await page.waitForSelector('[name=number]', { visible: true })
  assert.equal(await value('[name=number]'), 'S-1')
})

it('a wrong field opens the tab it is in', { allow: /^422 / }, async ({ page, open, click, type }) => {
  await open('/admin/tabbed-entries/create')
  const [, second] = await page.$$eval('.nv-form [role=tab]', tabs => tabs.map(tab => `#${CSS.escape(tab.id)}`))
  await type('[name=number]', 'T-1')
  await page.select('[name=kind]', 'rope')
  await click(second)
  await page.waitForSelector('[name=quantity]', { visible: true })
  await type('[name=quantity]', '3')
  await click('.nv-form [role=tab]')
  await page.waitForSelector('[name=number]', { visible: true })
  await click('.nv-form-actions button[type=submit]')
  // The amount is missing, on the other tab.
  await page.waitForSelector('[name=amount_cents]', { visible: true })
})

for (const [where, options] of Object.entries({ 'a wide window': {}, 'a phone': { width: 390, height: 760 } })) {
  it(`a long notice stays inside ${where} and leaves the bell and the menu free`, options, async ({ page, open, until }) => {
    await open(list)
    await page.evaluate(() => document.dispatchEvent(new CustomEvent('navis:notify', {
      detail: { notifications: [{ title: 'Imported', status: 'success', body: '9,988 saved, 12 rows need a fix. The file with them waits for you until tomorrow.' }] },
    })))
    await until(() => document.querySelector('.nv-notification') && !document.getAnimations().some(one => one.playState === 'running'))
    const { box, covered } = await page.evaluate(() => {
      const box = document.querySelector('.nv-notification').getBoundingClientRect()
      const over = other => box.left < other.right && box.right > other.left && box.top < other.bottom && box.bottom > other.top
      const covered = ['.nv-bell-button', '.nv-avatar-button'].filter(one => over(document.querySelector(one).getBoundingClientRect()))
      return { box: { left: box.left, right: innerWidth - box.right }, covered }
    })
    assert.ok(box.left >= 0 && box.right >= 0, JSON.stringify(box))
    assert.deepEqual(covered, [])
  })
}

it("a notice leaves the user's menu free in a panel without the bell", async ({ page, open, until }) => {
  await open(list)
  await page.evaluate(() => {
    for (const bell of document.querySelectorAll('[data-bell]')) bell.remove()
    document.dispatchEvent(new CustomEvent('navis:notify', { detail: { notifications: [{ title: 'Imported', status: 'success' }] } }))
  })
  await until(() => document.querySelector('.nv-notification') && !document.getAnimations().some(one => one.playState === 'running'))
  const [notice, menu] = await page.evaluate(() => ['.nv-notification', '.nv-avatar-button'].map(one => { const { left, right } = document.querySelector(one).getBoundingClientRect(); return { left, right } }))
  assert.ok(notice.right <= menu.left, JSON.stringify({ notice, menu }))
})
