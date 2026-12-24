import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { it } from './browser.mjs'

const importing = '/admin/entries/import'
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
  await click('.nv-table-tools a[href$="/import"]')
  await until(() => location.pathname.endsWith('/import'))
  await choose(page, 'old.csv', old)
  await until(() => document.querySelector('[data-upload-chosen]:not([hidden])')?.innerText.includes('old.csv'))
  await click(next)
  await page.waitForSelector('#nv-import-number')
  assert.equal(await value('#nv-import-encoding'), 'windows-1252')
  assert.equal(await value('#nv-import-separator'), ';')
  assert.equal(await value('#nv-import-number'), '0')
  assert.equal(await value('#nv-import-kind'), '2')
  assert.equal(await value('#nv-import-quantity'), '')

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
