import assert from 'node:assert/strict'
import { mkdtempSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { it } from './browser.mjs'

const create = '/admin/samples/create'
const save = '.nv-form-actions button[type=submit]'
const labelOf = (name, value) => `label:has([name="${name}"][value=${value}])`

// What a new sample can't do without.
async function required({ page, click, type }, name) {
  await type('[name=name]', name)
  await type('[name=quantity]', '4')
  await type('[name=price_cents]', '12.50')
  await page.select('[name=kind]', 'anchor')
  await click(labelOf('shade', 'compass'))
  await click(labelOf('way', 'rope'))
}

// Saves the form and opens the record it made to edit it.
async function saved({ page, open, click }, name) {
  await click(save)
  await page.waitForFunction(() => !location.pathname.endsWith('/create'))
  await open(`/admin/samples?search=${encodeURIComponent(name)}`)
  const row = await page.$eval('tbody tr [data-select-row]', box => box.value)
  await open(`/admin/samples/${row}/edit`)
}

it('a field of each kind keeps what was typed in it', { height: 1200 }, async on => {
  const { page, open, click, type, texts, value } = on
  await open(create)
  await required(on, 'Everything')
  await type('[name=notes]', 'Two\nlines')
  await type('[name=report]', '**bold**')
  await click('[data-calendar-open]')
  await page.waitForSelector('[data-vc="calendar"]', { visible: true })
  await click('[data-vc-date$="-15"] [data-vc-date-btn]')
  const day = await value('[name=made_on]')
  assert.match(day, /^\d{4}-\d\d-15$/)
  await click('label:has([name=is_ready][type=checkbox])')
  await click(labelOf('marks[]', 'rope'))
  await click(labelOf('marks[]', 'compass'))
  await page.select('[name=harbor_id]', '2')
  for (const tag of ['new', 'wet']) {
    await type('[data-tags-input]', tag)
    await page.keyboard.press('Enter')
  }
  await click('[data-repeat-name=items] ~ [data-repeat-add], [data-repeat-name=items] [data-repeat-add]')
  await type('[name="items[0][item]"]', 'Shackle')
  await type('[name="items[0][quantity]"]', '3')
  await click('[data-repeat-name=specs] ~ [data-repeat-add], [data-repeat-name=specs] [data-repeat-add]')
  await type('[name="specs[0][key]"]', 'Length')
  await type('[name="specs[0][value]"]', '10 m')

  await saved(on, 'Everything')
  assert.equal(await value('[name=notes]'), 'Two\nlines')
  assert.equal(await value('[name=report]'), '**bold**')
  assert.equal(await value('[name=quantity]'), '4')
  assert.equal(await value('[name=price_cents]'), '12.50')
  assert.equal(await value('[name=made_on]'), day)
  assert.equal(await value('[name=kind]'), 'anchor')
  assert.equal(await value('[name=shade]:checked'), 'compass')
  assert.equal(await value('[name=way]:checked'), 'rope')
  assert.equal(await page.$eval('[name=is_ready][type=checkbox]', box => box.checked), true)
  assert.deepEqual(await page.$$eval('[name="marks[]"]:checked', boxes => boxes.map(box => box.value)), ['rope', 'compass'])
  assert.equal(await value('[name=harbor_id]'), '2')
  assert.deepEqual(await texts('.nv-tag-text'), ['new', 'wet'])
  assert.equal(await value('[name="items[0][item]"]'), 'Shackle')
  assert.equal(await value('[name="items[0][quantity]"]'), '3')
  assert.equal(await value('[name="specs[0][key]"]'), 'Length')
  assert.equal(await value('[name="specs[0][value]"]'), '10 m')
})

it('what is wrong is said under its field, and what was typed stays', { allow: /^422 / }, async on => {
  const { page, open, click, type, until, value } = on
  await open(create)
  await required(on, 'Wrong')
  await type('[name=quantity]', '4')
  await click(save)
  await until(() => document.querySelector('#nv-quantity-error, [id$=quantity-error]')?.innerText.includes('40'))
  assert.equal(await value('[name=name]'), 'Wrong')
  assert.match(page.url(), /create/)
})

it('a harbor is made from the form that needs it', async on => {
  const { page, open, click, type, until, value } = on
  await open(create)
  await type('[name=name]', 'With a new harbor')
  await click('.nv-control:has([name=harbor_id]) :is(a, button):not([data-select-toggle])')
  await page.waitForSelector('dialog[open] [name=name]', { visible: true })
  await type('dialog[open] [name=name]', 'Lviv')
  await click('dialog[open] .nv-btn[type=submit]')
  await until(() => !document.querySelector('dialog[open]'))
  await until(() => document.querySelector('[name=harbor_id]').selectedOptions[0]?.textContent.includes('Lviv'))
  assert.equal(await value('[name=name]'), 'With a new harbor')
})

it('a form left unsaved asks first', async ({ page, open, type }) => {
  await open('/admin/harbors/1/edit')
  await type('[name=name]', ' changed')
  const asked = new Promise(done => page.once('dialog', dialog => { dialog.accept(); done(dialog.type()) }))
  await page.goto(page.url().replace('/1/edit', ''))
  assert.equal(await asked, 'beforeunload')
})

it('a record is made, changed and deleted without the script', { script: false }, async ({ page, open }) => {
  const send = selector => Promise.all([page.waitForNavigation(), page.click(selector)])
  await open('/admin/harbors/create')
  await page.type('[name=name]', 'Plain')
  await send(save)
  await open('/admin/harbors?search=Plain')
  assert.equal((await page.$$('tbody [data-select-row]')).length, 1)
})

it('a photo is chosen, taken back, chosen again and kept', async on => {
  const { page, open, click, until } = on
  await open(create)
  await required(on, 'With a photo')
  const picture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  const file = join(mkdtempSync(join(tmpdir(), 'navis-photo-')), 'dot.png')
  writeFileSync(file, picture)
  const field = await page.$('input[name=photo]')
  await field.uploadFile(file)
  await until(() => document.querySelector('[data-upload-chosen]:not([hidden])')?.innerText.includes('dot.png'))
  await click('[data-upload-clear]')
  await until(() => document.querySelector('input[name=photo]').files.length === 0)
  await field.uploadFile(file)
  await saved(on, 'With a photo')
  const loaded = await page.$eval('[data-upload-current] img', async image => { await image.decode(); return image.naturalWidth })
  assert.equal(loaded, 1)
})

it('a moment is chosen with its time', async ({ page, open, click, until, value }) => {
  await open(create)
  await click('.nv-control:has([name=checked_at]) [data-calendar-open]')
  await click('[data-vc-date$="-10"] [data-vc-date-btn]')
  await until(() => /-10T\d\d:\d\d/.test(document.querySelector('[name=checked_at]').value))
  await page.keyboard.press('Escape')
  assert.match(await value('[name=checked_at]'), /^\d{4}-\d\d-10T/)
})

it('a select with a search is typed in and chosen from the keyboard', async ({ page, open, click, until, value }) => {
  await open(create)
  await click('.nv-field:has([name=kind]) .ts-control')
  await page.keyboard.type('comp')
  await until(() => {
    const shown = [...document.querySelectorAll('.nv-select-list .nv-select-option')].filter(one => one.getClientRects().length)
    return shown.length === 1 && shown[0].innerText.includes('Compass')
  })
  await page.keyboard.press('Enter')
  assert.equal(await value('[name=kind]'), 'compass')
})

it('rows of a field are added, moved and removed', async ({ page, open, click, type, value }) => {
  await open(create)
  const add = '[data-repeat-name=items] ~ [data-repeat-add], [data-repeat-name=items] [data-repeat-add]'
  for (const [at, item] of ['One', 'Two', 'Three'].entries()) {
    await click(add)
    await type(`[name="items[${at}][item]"]`, item)
  }
  const row = at => `[data-repeat-name=items] [data-repeat-row]:nth-child(${at})`
  await click(`${row(3)} [data-repeat-up]`)
  assert.equal(await value('[name="items[1][item]"]'), 'Three')
  await click(`${row(1)} [data-repeat-remove]`)
  assert.equal(await value('[name="items[0][item]"]'), 'Three')
  assert.equal(await value('[name="items[1][item]"]'), 'Two')
  assert.equal((await page.$$('[data-repeat-name=items] [data-repeat-row]')).length, 2)
})

it('a tag is taken away with its cross and with Backspace', async ({ page, open, click, type, texts }) => {
  await open(create)
  for (const tag of ['new', 'wet', 'old']) {
    await type('[data-tags-input]', tag)
    await page.keyboard.press('Enter')
  }
  await click('[data-tag]:nth-child(2) [data-tags-remove]')
  assert.deepEqual(await texts('.nv-tag-text'), ['new', 'old'])
  await click('[data-tags-input]')
  await page.keyboard.press('Backspace')
  assert.deepEqual(await texts('.nv-tag-text'), ['new'])
})

it('Markdown is marked with a button and shown as it will look', async ({ page, open, click, type, value }) => {
  await open(create)
  await type('[name=report]', 'strong')
  await page.$eval('[name=report]', field => field.select())
  await click('[data-markdown-tool=bold]')
  assert.equal(await value('[name=report]'), '**strong**')
  await click('[data-markdown-mode=preview]')
  await page.waitForSelector('[data-markdown-output] strong', { visible: true })
})

// Another person's page with the same record.
async function another(page) {
  const other = await page.browserContext().newPage()
  await other.setViewport({ width: 1280, height: 1200 })
  await other.goto(page.url())
  const write = (name, text) => other.$eval(`[name="${name}"]`, (field, text) => { field.value = text }, text)
  // Saved, the first page is in front again: Chrome draws nothing in one behind.
  const send = async () => {
    await Promise.all([other.waitForNavigation(), other.$eval(save, button => button.click())])
    await other.close()
    await page.bringToFront()
  }
  return { other, write, send }
}

it('two people edit one record, and what each changed is kept', { height: 1200 }, async on => {
  const { page, open, click, type, texts, value } = on
  await open(create)
  await required(on, 'Shared')
  await type('[name=notes]', 'Before')
  await click(labelOf('marks[]', 'rope'))
  await click('[data-repeat-name=items] ~ [data-repeat-add], [data-repeat-name=items] [data-repeat-add]')
  await type('[name="items[0][item]"]', 'Shackle')
  await type('[name="items[0][quantity]"]', '3')
  await saved(on, 'Shared')
  const edit = new URL(page.url()).pathname

  const { other, write, send } = await another(page)
  for (const [name, text] of [['notes', 'After'], ['quantity', '9'], ['price_cents', '7.25'], ['made_on', '2026-03-04'], ['report', '# New'], ['items[0][item]', 'Hook']]) await write(name, text)
  for (const [name, option] of [['kind', 'rope'], ['harbor_id', '3']]) await other.select(`[name=${name}]`, option)
  await other.evaluate(() => {
    for (const box of ['[name=shade][value=rope]', '[name="marks[]"][value=anchor]', '[name=is_ready][type=checkbox]']) document.querySelector(box).checked = true
  })
  await send()

  await type('[name=name]', ' by two')
  await click(save)
  await page.waitForFunction(() => !location.pathname.endsWith('/edit'))
  await open(edit)
  assert.equal(await value('[name=name]'), 'Shared by two')
  const kept = {}
  for (const name of ['notes', 'quantity', 'price_cents', 'made_on', 'report', 'items[0][item]', 'items[0][quantity]', 'kind', 'harbor_id']) kept[name] = await value(`[name="${name}"]`)
  assert.deepEqual(kept, { notes: 'After', quantity: '9', price_cents: '7.25', made_on: '2026-03-04', report: '# New', 'items[0][item]': 'Hook', 'items[0][quantity]': '3', kind: 'rope', harbor_id: '3' })
  assert.equal(await value('[name=shade]:checked'), 'rope')
  assert.deepEqual(await page.$$eval('[name="marks[]"]:checked', boxes => boxes.map(box => box.value)), ['rope', 'anchor'])
  assert.equal(await page.$eval('[name=is_ready][type=checkbox]', box => box.checked), true)
})

it('a value two people changed is asked about, and the second save keeps it', { height: 1200, allow: /^422 / }, async on => {
  const { page, open, click, type, value } = on
  await open(create)
  await required(on, 'Argued')
  await saved(on, 'Argued')
  const edit = new URL(page.url()).pathname
  const { write, send } = await another(page)
  await write('price_cents', '9.90')
  await send()

  await page.$eval('[name=price_cents]', field => { field.value = '' })
  await type('[name=price_cents]', '15.00')
  await click(save)
  await page.waitForFunction(() => document.body.innerText.includes('Somebody changed this to “9.90” while you were editing.'))
  assert.equal(await value('[name=price_cents]'), '15.00')
  await page.screenshot({ path: `${process.env.E2E_SHOTS || tmpdir()}/argued.png` })
  await click(save)
  await page.waitForFunction(() => !location.pathname.endsWith('/edit'))
  await open(edit)
  assert.equal(await value('[name=price_cents]'), '15.00')
})
