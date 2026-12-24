import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { it } from './browser.mjs'

const create = '/admin/trips/create'
const offered = (field, wanted) => [(field, wanted) => {
  const labels = [...document.querySelector(`[name=${field}]`).options].filter(one => one.value).map(one => one.textContent.trim())
  return wanted.every(label => labels.includes(label)) && labels.length === wanted.length
}, field, wanted]

it('a field offers what fits another, and lets go of what no longer does', async ({ page, open, until, value }) => {
  await open(create)
  await page.select('[name=boat]', 'canoe')
  await until(...offered('engine', ['Paddle', 'Electric']))
  await page.select('[name=engine]', 'electric')
  await page.select('[name=boat]', 'ferry')
  await until(...offered('engine', ['Diesel', 'Electric']))
  assert.equal(await value('[name=engine]'), 'electric', 'it still fits')
  await page.select('[name=engine]', 'diesel')
  await page.select('[name=boat]', 'canoe')
  await until(...offered('engine', ['Paddle', 'Electric']))
  assert.equal(await value('[name=engine]'), '')
  await page.waitForSelector('[data-options-of=engine] [data-options-cleared]')

  await page.select('[name=harbor_id]', '2')
  await until(...offered('task_id', ['Patch']))
})

it('a field shows while another holds a value, and is sent only then', async ({ page, open, click, type, until }) => {
  await open(create)
  const shown = () => page.$eval('[name=nights]', field => field.getClientRects().length > 0 && !field.disabled)
  assert.equal(await shown(), false)
  await click('label:has([name=is_long][type=checkbox])')
  await until(() => !document.querySelector('[name=nights]').disabled)
  assert.equal(await shown(), true)
  await type('[name=nights]', '3')
  await click('label:has([name=is_long][type=checkbox])')
  await until(() => document.querySelector('[name=nights]').disabled)
})

it('a field is checked as one leaves it, and again as it is put right', { allow: /^422 / }, async ({ page, open, type, until }) => {
  await open(create)
  await type('[name=name]', 'Much longer than twelve')
  await page.keyboard.press('Tab')
  await until(() => document.querySelector('[id$=name-error]')?.innerText.includes('12'))
  // Nobody touched the others.
  assert.equal((await page.$$('.nv-form .nv-field.is-invalid')).length, 1)
  await page.focus('[name=name]')
  await page.keyboard.down('Control')
  await page.keyboard.press('a')
  await page.keyboard.up('Control')
  await page.keyboard.type('Short')
  await until(() => !document.querySelector('.nv-form .nv-field.is-invalid'))
})

it('several photos are added, taken back and saved with the stops', async ({ page, open, click, type, until }) => {
  const picture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  const folder = mkdtempSync(join(tmpdir(), 'navis-photos-'))
  const [one, two, three] = ['one', 'two', 'three'].map(name => {
    const path = join(folder, `${name}.png`)
    writeFileSync(path, picture)
    return path
  })
  await open(create)
  await type('[name=name]', 'Pictured')
  await page.select('[name=harbor_id]', '1')
  await page.select('[name=boat]', 'ferry')
  await until(...offered('engine', ['Diesel', 'Electric']))
  await page.select('[name=engine]', 'diesel')
  await click('label:has([name="stops[]"][value="2"])')
  const field = await page.$('input[name="gallery[]"]')
  const chosen = count => [count => document.querySelectorAll('[data-upload-chosen-list] [data-upload-unchoose]').length === count, count]
  await field.uploadFile(one, two)
  await until(...chosen(2))
  await field.uploadFile(three)
  await until(...chosen(3))
  await click('[data-upload-unchoose][data-index="0"]')
  await until(...chosen(2))
  await click('.nv-form-actions button[type=submit]')
  await until(() => !location.pathname.endsWith('/create'))
  await open('/admin/trips')
  const row = await page.$$eval('tbody tr', rows => rows.find(row => row.innerText.includes('Pictured')).querySelector('[data-select-row]').value)
  await open(`/admin/trips/${row}/edit`)
  assert.equal((await page.$$('[data-upload-current] img, .nv-upload-stored img')).length, 2)
  assert.deepEqual(await page.$$eval('[name="stops[]"]:checked', boxes => boxes.map(box => box.value)), ['2'])
})

const sail = async ({ page, open, click }, name) => {
  await open('/admin/trips')
  const row = await page.$$eval('tbody tr', (rows, name) => rows.find(row => row.innerText.includes(name)).querySelector('[data-select-row]').value, name)
  await click(`[data-select-row][value="${row}"]`)
  await click('.nv-bulk [formaction$="/bulk/sail"]')
  await page.waitForSelector('.nv-notification[data-batch]', { visible: true })
}
const news = text => [text => [...document.querySelectorAll('.nv-notification')].some(one => one.innerText.includes(text)), text]

it('a notice follows the work of the queue over the pages to its end', async on => {
  const { page, open, until } = on
  await sail(on, 'North')
  await open('/admin/harbors')
  await page.waitForSelector('.nv-notification[data-batch]', { visible: true })
  await page.waitForFunction(...[news('Everyone is back')[0], { timeout: 20000 }, 'Everyone is back'])
  await until(() => !document.querySelector('.nv-notification[data-batch]'))
})

it('the work of the queue is stopped from its notice', async on => {
  const { page, click } = on
  await sail(on, 'South')
  await click('.nv-notification [data-batch-stop]')
  await page.waitForSelector('#nv-confirm[open]')
  await click('#nv-confirm .nv-btn[type=submit], #nv-confirm .nv-modal-footer .nv-btn:not([data-variant=outlined])')
  await page.waitForFunction(...[news('Stopped')[0], { timeout: 15000 }, 'Stopped'])
})
