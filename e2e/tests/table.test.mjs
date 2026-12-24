import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const list = '/admin/entries'
const number = 'tbody td[data-col=number]'
const rows = count => [count => document.querySelectorAll('tbody tr:has([data-select-row])').length === count, count]

it('a table searches as one types and keeps it in the address', async ({ page, open, type, until }) => {
  await open(list)
  await type('#nv-search', 'E-01')
  await until(...rows(10))
  assert.match(page.url(), /search=E-01/)
  await page.reload()
  assert.equal(await page.$$eval('tbody tr:has([data-select-row])', found => found.length), 10)
})

it('a click on a heading sorts, and another turns the order', async ({ page, open, click, until, texts }) => {
  await open(list)
  const sorted = way => [way => document.querySelector('thead th[data-col=amount_cents]').getAttribute('aria-sort') === way, way]
  await click('thead th[data-col=amount_cents] :is(a, button)')
  await until(...sorted('ascending'))
  assert.match((await texts(number))[0], /E-001/)
  await click('thead th[data-col=amount_cents] :is(a, button)')
  await until(...sorted('descending'))
  assert.match((await texts(number))[0], /E-045/)
  assert.match(page.url(), /sort=/)
})

it('a filter is set from its menu and cleared', async ({ page, open, click, until }) => {
  await open(`${list}?kind=rope`)
  await until(...rows(15))
  await click('[data-filter-chip=kind] summary')
  await page.waitForSelector('[data-filter-chip=kind] [data-dropdown-panel]', { visible: true })
  await page.keyboard.press('Escape')
  await click('.nv-filters > .nv-link')
  await until(...rows(20))
})

it('a tab and the pages', async ({ page, open, click, until }) => {
  await open(list)
  await click('.nv-list-tabs a:nth-of-type(2)')
  await until(...rows(9))
  await open(list)
  await click('.nv-pagination [rel=next]')
  await until(() => document.querySelector('tbody td[data-col=number]').innerText.includes('E-021'))
  assert.match(page.url(), /page=2/)
})

it('selecting rows moves none of them, and what is exported is the selected', async ({ page, open, click, until }) => {
  await open(list)
  const top = () => page.$eval('tbody tr:nth-child(3)', row => row.getBoundingClientRect().top)
  const before = await top()
  await click('tbody tr:nth-child(1) [data-select-row]')
  await click('tbody tr:nth-child(2) [data-select-row]')
  await until(() => document.querySelector('[data-bulk-count]').innerText.startsWith('2 '))
  assert.ok(Math.abs((await top()) - before) < 0.5, 'the rows moved')
  assert.equal(await page.$eval('.nv-table-tools a[download]', link => getComputedStyle(link).visibility), 'hidden')
  const sent = page.waitForRequest(request => request.method() === 'POST' && request.url().endsWith('/export'))
  await click('.nv-bulk [data-download]')
  const keys = new URLSearchParams((await sent).postData()).getAll('records[]')
  assert.equal(keys.length, 2)
  await click('.nv-bulk-clear')
  await until(() => !document.querySelector('[data-select-row]:checked') && !document.querySelector('.nv-bulk').getClientRects().length)
})

it('the toolbar starts where the title does', async ({ page, open }) => {
  await open(list)
  const [title, search] = await page.evaluate(() => ['.nv-page-title', '.nv-search-form'].map(one => document.querySelector(one).getBoundingClientRect().left))
  assert.ok(Math.abs(title - search) < 2, `${title} and ${search}`)
})

it('a column is hidden and shown again', async ({ page, open, click, until }) => {
  await open(list)
  const seen = name => page.$eval(`thead th[data-col=${name}]`, head => head.getClientRects().length > 0).catch(() => false)
  assert.equal(await seen('is_paid'), false)
  await click('[data-dropdown]:has([data-column-manager]) summary')
  const saved = page.waitForResponse(answer => answer.url().includes('/columns/entries'))
  await click('label:has([data-column-toggle=is_paid])')
  await saved
  await until(() => document.querySelector('thead th[data-col=is_paid]')?.getClientRects().length > 0)
  await page.reload()
  assert.equal(await seen('is_paid'), true)
})

it('a cell is changed in its place', async ({ page, open, click, until }) => {
  await open(`${list}?search=E-044`)
  await click('tbody td[data-col=quantity] button')
  await page.waitForSelector('tbody [data-cell-form] input[name=value]', { visible: true })
  await page.keyboard.down('Control')
  await page.keyboard.press('a')
  await page.keyboard.up('Control')
  await page.keyboard.type('77')
  await page.keyboard.press('Enter')
  await until(() => document.querySelector('tbody td[data-col=quantity]').innerText.includes('77'))
  await page.reload()
  assert.match(await page.$eval('tbody td[data-col=quantity]', cell => cell.innerText), /77/)
})

it('a filter is chosen from the menu of all of them', async ({ page, open, click, until }) => {
  await open(list)
  await click('[data-dropdown]:has([data-filter-menu]) > summary')
  await click('[data-filter-open=kind]')
  await click('[data-filter-pane=kind] label:has([value=anchor])')
  await until(...rows(15))
  assert.match(page.url(), /kind=anchor/)
  assert.ok(await page.$('[data-filter-chip=kind]'))
})

it('rows are gathered by a column', async ({ page, open, click, until }) => {
  await open(list)
  await click('[data-dropdown]:has([href*="group=kind"]) > summary')
  await click('[role=menuitem][href*="group=kind"]')
  await until(() => location.search.includes('group=kind'))
  assert.match(await page.$eval('tbody', body => body.innerText), /Anchor/)
})

const others = '/admin/tabbed-entries'
const cell = (row, name) => `tbody tr:has([value="${row}"]) td[data-col=${name}]`

it('a cell is left as it was with Escape, and says what is wrong with it', { allow: /^422 / }, async ({ page, open, click, until }) => {
  await open(others)
  const field = `${cell(30, 'number')} [data-cell-form] input[name=value]`
  await click(`${cell(30, 'number')} [data-cell-focus]`)
  await page.waitForSelector(field, { visible: true })
  await page.keyboard.type('Else')
  await page.keyboard.press('Escape')
  await until(field => !document.querySelector(field), field)
  assert.match(await page.$eval(cell(30, 'number'), one => one.innerText), /E-030/)
  await click(`${cell(30, 'number')} [data-cell-focus]`)
  await page.waitForSelector(field, { visible: true })
  await page.keyboard.press('Backspace')
  await page.keyboard.press('Enter')
  await until(row => document.querySelector(row).querySelector('[data-cell-error]')?.innerText || document.querySelector(row).querySelector('input:invalid'), cell(30, 'number'))
})

it('a choice and a switch are changed in their cells', async ({ page, open, click, until }) => {
  await open(others)
  await click(`${cell(31, 'kind')} [data-cell-focus]`)
  await page.waitForSelector(`${cell(31, 'kind')} select[name=value]`)
  await page.select(`${cell(31, 'kind')} select[name=value]`, 'anchor')
  await until(row => document.querySelector(row).innerText.includes('Anchor') && !document.querySelector(row).querySelector('select'), cell(31, 'kind'))
  const paid = () => page.$eval(`${cell(31, 'is_paid')} [data-cell-focus]`, one => one.getAttribute('aria-checked') || one.getAttribute('aria-pressed'))
  const before = await paid()
  const saved = page.waitForResponse(answer => answer.url().includes('/_cells/is_paid'))
  await click(`${cell(31, 'is_paid')} [data-cell-focus]`)
  await saved
  await page.reload()
  assert.notEqual(await paid(), before)
  assert.match(await page.$eval(cell(31, 'kind'), one => one.innerText), /Anchor/)
})

it('columns are put in another order from the keyboard and with the mouse', async ({ page, open, click, until }) => {
  await open(others)
  const columns = '[data-dropdown]:has([data-column-manager]) summary'
  const order = () => page.$$eval('thead th[data-col]', heads => heads.map(head => head.dataset.col))
  const ordered = wanted => [wanted => [...document.querySelectorAll('thead th[data-col]')].map(head => head.dataset.col).join() === wanted, wanted]
  assert.deepEqual(await order(), ['number', 'kind', 'is_paid'])
  await click(columns)
  let saved = page.waitForResponse(answer => answer.url().includes('/columns/'))
  await page.focus('[data-column-move=down][value="c:number"]')
  await page.keyboard.press('Enter')
  await until(...ordered('kind,number,is_paid'))
  await saved
  await page.reload()
  assert.deepEqual(await order(), ['kind', 'number', 'is_paid'])

  await click(columns)
  await until(() => !document.getAnimations().some(one => one.playState === 'running'))
  const middle = name => page.$eval(`[data-manager-item]:has([value="c:${name}"]) .nv-columns-drag`, grip => {
    const box = grip.getBoundingClientRect()
    return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  })
  const [from, to] = [await middle('is_paid'), await middle('kind')]
  saved = page.waitForResponse(answer => answer.url().includes('/columns/'))
  await page.mouse.move(from.x, from.y)
  await page.mouse.down()
  await page.mouse.move(from.x, from.y - 8, { steps: 3 })
  await page.mouse.move(to.x, to.y - 4, { steps: 8 })
  await page.mouse.up()
  await until(...ordered('is_paid,kind,number'))
  await saved
})

it('a value is copied from its cell', async ({ page, open, click, until }) => {
  await page.browserContext().overridePermissions(process.env.E2E_URL, ['clipboard-read', 'clipboard-write', 'clipboard-sanitized-write'])
  await open(list)
  await click('tbody tr td[data-col=number] [data-copy]')
  await until(() => document.querySelector('[data-copy-feedback], .is-copied'))
})
