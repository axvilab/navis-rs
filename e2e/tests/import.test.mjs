import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { it } from './browser.mjs'

const importing = '/admin/entries/_import'
const next = '.nv-import-buttons button[type=submit]'
const samples = field => `tr:has([name="columns[${field}]"]) .nv-import-samples`

// "Number;Кількість;Kind" in windows-1251, as an old spreadsheet saves it.
const old = Buffer.concat([
  Buffer.from('Number;'), Buffer.from([0xCA, 0xB3, 0xEB, 0xFC, 0xEA, 0xB3, 0xF1, 0xF2, 0xFC]), Buffer.from(';Kind\r\nI-1;5;rope\r\nI-2;6;anchor\r\n'),
])

async function choose(page, name, bytes) {
  const file = join(mkdtempSync(join(tmpdir(), 'navis-import-')), name)
  writeFileSync(file, bytes)
  await (await page.waitForSelector('#nv-import-file')).uploadFile(file)
}

it('a file is dropped, its columns are found, and a choice shows its values at once', async ({ page, open, click, until, value, texts }) => {
  await open('/admin/entries')
  await click('.nv-table-tools a[href$="/_import"]')
  await until(() => location.pathname.endsWith("/_import"))
  await choose(page, 'old.csv', old)
  await until(() => document.querySelector('[data-upload-chosen]:not([hidden])')?.innerText.includes('old.csv'))
  await click(next)
  await page.waitForSelector('#nv-import-number')
  // Known by its words, though the panel is in English, and may be told otherwise.
  assert.equal(await value('#nv-import-encoding'), 'windows-1251')
  assert.equal(await value('#nv-import-separator'), ';')
  assert.equal(await value('#nv-import-number'), '0')
  assert.equal(await value('#nv-import-kind'), '2')
  assert.equal(await value('#nv-import-quantity'), '')

  await page.select('#nv-import-encoding', 'windows-1252')
  await until(() => !document.querySelector('#nv-import-quantity').innerText.includes('Кількість'))
  await page.select('#nv-import-encoding', 'windows-1251')
  await until(() => document.querySelector('#nv-import-quantity').innerText.includes('Кількість'))
  const address = page.url()
  await page.select('#nv-import-quantity', '1')
  await until(cell => document.querySelector(cell).innerText.includes('6'), samples('quantity'))
  assert.equal(page.url(), address)
  await page.reload()
  assert.equal(await value('#nv-import-quantity'), '1')
  assert.deepEqual(await texts(`${samples('number')} span`), ['I-1', 'I-2'])
})

it('a required column is asked for, and what is no CSV file is refused', { allow: /^422 / }, async ({ page, open, click }) => {
  await open(importing)
  await choose(page, 'sheet.xlsx', Buffer.from('PK\x03\x04 a spreadsheet', 'latin1'))
  await click(next)
  await page.waitForSelector('.nv-callout[data-color=danger]', { visible: true })
  await choose(page, 'few.csv', 'Number\nI-3\n')
  await click(next)
  await page.waitForSelector('#nv-import-number')
  await click(next)
  await page.waitForSelector('#nv-import-kind-error', { visible: true })
  assert.equal(await page.$('#nv-import-number-error'), null)
})

it('a file goes to its columns without the script', { script: false }, async ({ page, open }) => {
  const send = selector => Promise.all([page.waitForNavigation(), page.click(selector)])
  await open(importing)
  await choose(page, 'plain.csv', 'Number,Kind\nI-4,rope\n')
  await send(next)
  await page.select('#nv-import-kind', '')
  await send('.nv-import-update')
  assert.equal(await page.$eval('#nv-import-kind', field => field.value), '')
})

// Sends the file, and goes on from its columns with these choices.
async function toCheck({ page, open, click }, resource, text, choices = {}) {
  await open(`/admin/${resource}/_import`)
  await choose(page, 'rows.csv', text)
  await click(next)
  await page.waitForSelector('#nv-import-encoding')
  for (const [name, value] of Object.entries(choices)) {
    // A choice is sent at once, and the form comes back.
    const back = page.waitForResponse(answer => answer.request().method() === 'POST')
    await page.select(`#nv-import-${name}`, value)
    await back
    await page.waitForFunction((name, value) => document.querySelector(`#nv-import-${name}`)?.value === value, {}, name, value)
  }
  await click('[name=_next]')
}

const wrongRows = texts => texts('.nv-import-wrong tbody tr')

it('values are read as a spreadsheet writes them', async on => {
  const { page, until, texts } = on
  await toCheck(on, 'samples', [
    'Name;Quantity;Price;Made on;Opens at;Checked at;Is ready;Kind;Shade;Way;Harbor',
    'Good;12,00;45,50;24.12.2026;9:30;24.12.2026 10:15;yes;Anchor;rope;COMPASS;Odesa',
    'Bad;ten;45,505;31.02.2026;25:00;soon;maybe;Boat;rope;rope;Atlantis',
  ].join('\n'), { price_cents: '2' })
  await until(() => document.querySelector('.nv-callout')?.innerText.includes('Ready to import: 1. To fix: 1.'))
  const [bad] = await wrongRows(texts)
  for (const said of ['Bad', '“ten” isn\'t a number', '“31.02.2026” isn\'t a date', '“25:00” isn\'t a time',
    '“soon” isn\'t a date with a time', '“maybe” is neither yes nor no', '“Boat” isn\'t one of these: Rope, Anchor, Compass', 'No record is called “Atlantis”', 'Price']) {
    assert.ok(bad.includes(said), `${said} in ${bad}`)
  }
  assert.match(page.url(), /check$/)
})

it('a date that reads two ways is asked about', { allow: /^422 / }, async on => {
  const { page, click, until } = on
  await toCheck(on, 'entries', 'Number,Kind,Quantity,Amount,Sent on\nD-1,rope,1,5,03/04/2026\n', { amount_cents: '3' })
  await page.waitForSelector('#nv-import-dates-error', { visible: true })
  const back = page.waitForResponse(answer => answer.request().method() === 'POST')
  await page.select('#nv-import-dates', 'day')
  await back
  await until(() => !document.querySelector('#nv-import-dates-error'))
  await click('[name=_next]')
  await until(() => document.querySelector('.nv-callout')?.innerText.includes('Every row can be imported.'))
})

it('a long file is checked in portions by itself', async on => {
  const { page, until } = on
  const rows = Array.from({ length: 2500 }, (_, at) => `L-${at},rope,${at % 100},5`)
  let portions = 0
  page.on('request', request => { if (request.method() === 'POST' && request.url().endsWith('/check')) portions += 1 })
  await toCheck(on, 'entries', `Number,Kind,Quantity,Amount cents\n${rows.join('\n')}\nL-last,rope,100,5\n`)
  await page.waitForFunction(() => document.querySelector('.nv-import-wrong'), { timeout: 40000 })
  assert.ok(portions > 1, `${portions} portions`)
  await until(() => document.querySelector('.nv-callout').innerText.includes('Ready to import: 2,500. To fix: 1.'))
})

it('the rows are checked without the script', { script: false }, async ({ page, open }) => {
  const send = selector => Promise.all([page.waitForNavigation(), page.click(selector)])
  await open(importing)
  await choose(page, 'plain.csv', 'Number,Kind,Quantity,Amount cents\nP-1,rope,5,5\n')
  await send(next)
  await send('[name=_next]')
  await send('.nv-import-buttons button')
  assert.match(await page.$eval('.nv-callout', callout => callout.innerText), /Every row can be imported/)
})

it('what is wrong fits a phone', { width: 390, height: 760, dark: true }, async on => {
  const { page } = on
  await toCheck(on, 'entries', 'Number,Kind,Quantity,Amount cents\nA-number-as-long-as-they-come-in-real-files,Boat,500,x\n')
  await page.waitForSelector('.nv-import-wrong', { visible: true })
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true)
})

const over = [() => document.querySelector('.nv-callout')?.innerText.includes('The import is over'), { timeout: 40000 }]
const start = async ({ click, until }) => {
  await until(() => document.querySelector('[name=_start]'))
  await click('[name=_start]')
}

it('rows are saved, the wrong ones come back as a file, and put right they are imported too', async on => {
  const { page, open, until, texts } = on
  await toCheck(on, 'parcels', 'Code,Town\nZ-1,Town 007\nZ-2,Atlantis\nZ-3,town 009\n')
  await until(() => document.querySelector('.nv-callout')?.innerText.includes('Ready to import: 2. To fix: 1.'))
  await start(on)
  await page.waitForFunction(...over)
  assert.match(await page.$eval('.nv-callout', callout => callout.innerText), /Saved: 2\. Not saved: 1\./)
  const file = await page.evaluate(() => fetch(document.querySelector('a[href$="/unsaved"]').href).then(answer => answer.text()))
  assert.match(file, /Z-2,Atlantis,.*No record is called “Atlantis”/)

  await toCheck(on, 'parcels', file.replace('Z-2,Atlantis', 'Z-2,Town 008'))
  await start(on)
  await page.waitForFunction(...over)
  await open('/admin/parcels?search=Z-')
  assert.deepEqual((await texts('tbody td[data-col=code]')).sort(), ['Z-1', 'Z-2', 'Z-3'])
  assert.match((await texts('tbody tr')).join(), /Town 009/)
})

it('an import left in the middle goes on where it was, and tells of its end in the bell', async on => {
  const { page, open, click, until } = on
  const rows = Array.from({ length: 1800 }, (_, at) => `Y-${String(at).padStart(4, '0')},Town 010`)
  await toCheck(on, 'parcels', `Code,Town\n${rows.join('\n')}\n`)
  await page.waitForFunction(() => document.querySelector('[name=_start]'), { timeout: 40000 })
  await click('[name=_start]')
  await until(() => /\/write$/.test(location.pathname) && document.querySelector('[role=progressbar]'))
  const address = new URL(page.url()).pathname
  // While its first rows are being saved.
  await new Promise(done => setTimeout(done, 400))
  await open('/admin/harbors')
  await open(address)
  await page.waitForFunction(...over)
  assert.match(await page.$eval('.nv-callout', callout => callout.innerText), /Saved: 1,800\. Not saved: 0\./)
  assert.equal(await page.$eval('.nv-import-buttons .nv-btn', button => `${button.innerText.trim()} ${button.dataset.color || 'primary'}`), 'To the list primary')
  await open('/admin/parcels?search=Y-')
  assert.match(await page.$eval('main', main => main.innerText), /of 1,800 results/)
  await click('.nv-bell-button')
  await until(() => [...document.querySelectorAll('.nv-bell-item')].some(one => one.innerText.includes('The import is over') && one.innerText.includes('1,800')))
})

it('rows are saved without the script', { script: false }, async ({ page, open }) => {
  const send = selector => Promise.all([page.waitForNavigation(), page.click(selector)])
  await open('/admin/parcels/_import')
  await choose(page, 'plain.csv', 'Code,Town\nX-1,Town 011\n')
  await send(next)
  await send('[name=_next]')
  await send('.nv-import-buttons button')
  await send('[name=_start]')
  await send('.nv-import-buttons button')
  assert.match(await page.$eval('.nv-callout', callout => callout.innerText), /Saved: 1\. Not saved: 0\./)
})

it('a row of a record there is changes it, and any other is a new one', async on => {
  const { page, open, until, texts } = on
  await toCheck(on, 'parcels', 'Code,Town\nK-1,Town 020\n')
  await start(on)
  await page.waitForFunction(...over)
  await toCheck(on, 'known-parcels', 'Code,Town\nK-1,Town 021\nK-2,Town 022\n')
  await until(() => document.querySelector('.nv-callout')?.innerText.includes('New: 1. To change: 1. To fix: 0.'))
  await start(on)
  await page.waitForFunction(...over)
  await open('/admin/parcels?search=K-')
  assert.deepEqual((await texts('tbody tr')).map(row => row.replace(/\s+/g, ' ').trim()).sort(), ['K-1 Town 021', 'K-2 Town 022'])
})
