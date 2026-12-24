import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const select = name => `.nv-field:has([name="${name}"]) .ts-control`
const options = () => [...document.querySelectorAll('.nv-select-list .nv-select-option')].filter(one => one.getClientRects().length).map(one => one.innerText.trim())
const offers = wanted => [`(${options})().join() === ${JSON.stringify(wanted)}`]

it('a record is found among many, asked for as one types, and kept', async ({ page, open, click, type, until }) => {
  await open('/admin/parcels/create')
  await type('[name=code]', 'P-1')
  await click(select('town_id'))
  await page.keyboard.type('117')
  await until(...offers('Town 117'))
  await page.keyboard.press('Enter')
  // Several, of which the first two show and the rest are counted.
  await click(select('towns[]'))
  for (const at of ['101', '102', '103', '104']) {
    await page.keyboard.type(at)
    await until(...offers(`Town ${at}`))
    await page.keyboard.press('Enter')
    await until(at => [...document.querySelector('[name="towns[]"]').selectedOptions].some(one => one.textContent.includes(at)), at)
  }
  await page.keyboard.press('Escape')
  await until(() => document.querySelector('.nv-select-more-chips')?.innerText === '+2')
  await click('.nv-select-more-chips')
  await until(() => document.querySelector('.nv-select-more-chips').hidden)
  await click('.nv-form-actions button[type=submit]')
  await until(() => !location.pathname.endsWith('/create'))
  await open('/admin/parcels?search=P-1')
  assert.match(await page.$eval('tbody tr', row => row.innerText), /Town 117/)
  const row = await page.$eval('tbody [data-select-row]', box => box.value)
  await open(`/admin/parcels/${row}/edit`)
  assert.equal(await page.$eval('[name=town_id]', one => one.selectedOptions[0].textContent.trim()), 'Town 117')
  assert.equal(await page.$eval('[name="towns[]"]', one => one.selectedOptions.length), 4)
})

it('the list of a select goes on as it is scrolled', async ({ page, open, click, until }) => {
  await open('/admin/parcels/create')
  await click(select('town_id'))
  await until(`(${options})().length > 5`)
  const before = await page.evaluate(options)
  await until(before => {
    const list = document.querySelector('.nv-select-list .ts-dropdown-content')
    list.scrollTop = list.scrollHeight
    return document.querySelectorAll('.nv-select-list .nv-select-option').length > before
  }, before.length)
})

it('a record is attached to a list under a form', async ({ page, open, click, until }) => {
  await open('/admin/harbors/3/edit')
  const rows = count => [count => document.querySelectorAll('.nv-related-area tbody [data-select-row]').length === count, count]
  await until(...rows(0))
  const [attach] = await page.$$eval('.nv-related-area :is(a, button, summary)', found => found.filter(one => one.innerText.trim() === 'Attach').map(one => { one.id ||= 'to-attach'; return one.id }))
  await click(`#${attach}`)
  await page.waitForSelector('form[data-attach] select, dialog[open] select')
  assert.equal(await page.$eval('[data-attach-submit]', button => button.disabled), true)
  await click('form[data-attach] .ts-control')
  await page.keyboard.type('Oil')
  await until(...offers('Oil'))
  await page.keyboard.press('Enter')
  await until(() => !document.querySelector('[data-attach-submit]').disabled)
  // Escape puts away the list alone, which stands over the button.
  await page.keyboard.press('Escape')
  await click('[data-attach-submit]')
  // It has another harbor, which is said first.
  await until(() => document.querySelector('dialog[open]')?.innerText.includes('It leaves Gdansk.'))
  await click('dialog[open] .nv-form-actions .nv-btn[type=submit], dialog[open] .nv-btn[type=submit]')
  await until(...rows(1))
})

it('what is typed at once is found, though the first page is asked for after it', async ({ page, open, click, until }) => {
  await open('/admin/parcels/create')
  await click(select('town_id'))
  await page.keyboard.type('117')
  // The box asks for it as it takes the focus, which may come this late.
  await page.evaluate(() => document.querySelector('[name=town_id]').tomselect.load(''))
  await until(...offers('Town 117'))
  // The words taken away, the first page comes after all.
  for (let more = 3; more > 0; more--) await page.keyboard.press('Backspace')
  await until(`(${options})().length > 5`)
})

it('a list left with Escape stays closed when a late answer comes', async ({ page, open, click, until }) => {
  await open('/admin/parcels/create')
  await click(select('town_id'))
  await until(`(${options})().length > 5`)
  const chrome = await page.createCDPSession()
  await chrome.send('Network.enable')
  await chrome.send('Network.emulateNetworkConditions', { offline: false, latency: 500, downloadThroughput: -1, uploadThroughput: -1 })
  const answer = page.waitForResponse(answer => answer.url().includes('search=11'))
  await page.keyboard.type('11')
  await page.waitForRequest(request => request.url().includes('search=11'))
  await page.keyboard.press('Escape')
  await answer
  await new Promise(done => setTimeout(done, 200))
  assert.equal((await page.evaluate(options)).length, 0)
  // And opens again for more: Escape took the words away.
  await page.keyboard.type('117')
  await until(...offers('Town 117'))
})
