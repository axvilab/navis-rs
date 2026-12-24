import assert from 'node:assert/strict'
import { it } from './browser.mjs'

const menu = '[data-dropdown]:has(.nv-views) > summary'
const shows = name => [name => document.querySelector('[data-views-button]')?.innerText.trim().startsWith(name), name]

it('a list is saved as a view, opened again with one click, changed and deleted', async ({ page, open, click, type, until, texts }) => {
  await open('/admin/entries?tab=not-sent&sort=-amount_cents')
  const rows = await texts('tbody td[data-col=number]')
  // A column more, which the view keeps too.
  await click('[data-dropdown]:has([data-column-manager]) summary')
  const kept = page.waitForResponse(answer => answer.url().includes('/columns/entries'))
  await click('label:has([data-column-toggle=is_paid])')
  await kept
  await page.keyboard.press('Escape')
  await click(menu)
  await type('[data-new-view] [name=name]', 'To send')
  await click('[data-new-view] button[type=submit]')
  await until(...shows('To send'))

  // Another day: the list as it opens by itself, without the column.
  await open('/admin/entries')
  await click('[data-dropdown]:has([data-column-manager]) summary')
  const back = page.waitForResponse(answer => answer.url().includes('/columns/entries'))
  await click('label:has([data-column-toggle=is_paid])')
  await back
  await open('/admin/entries')
  await until(() => !document.querySelector('thead th[data-col=is_paid]')?.getClientRects().length)
  await click(menu)
  const [link] = await page.$$eval('.nv-views-list a', links => links.filter(link => link.innerText.trim() === 'To send').map(link => link.getAttribute('href')))
  await click(`.nv-views-list a[href="${link}"]`)
  await until(...shows('To send'))
  assert.deepEqual(await texts('tbody td[data-col=number]'), rows)
  assert.ok(await page.$eval('thead th[data-col=is_paid]', head => head.getClientRects().length))
  assert.equal(await page.$('[data-views-button][data-changed]'), null)

  // The whole list has the columns chosen for it, not the view's.
  await click(menu)
  await click('.nv-views-list li:first-child a')
  await until(...shows('Saved views'))
  assert.equal(await page.$eval('thead th[data-col=is_paid]', head => head.getClientRects().length), 0)
  await open(link)
  await until(...shows('To send'))
  assert.ok(await page.$eval('thead th[data-col=is_paid]', head => head.getClientRects().length))

  // Changed, it says so, and keeps the change when asked to.
  await click('thead th[data-col=number] :is(a, button)')
  await page.waitForSelector('[data-views-button][data-changed]')
  await click(menu)
  await click('.nv-views-form [value=save]')
  await until(() => document.querySelector('[data-views-button]') && !document.querySelector('[data-views-button][data-changed]'))
  await until(...shows('To send'))

  await click(menu)
  await click('.nv-views-more > summary')
  await click('.nv-views-form [value=delete]')
  await page.waitForSelector('#nv-confirm[open]')
  await click('#nv-confirm .nv-modal-footer .nv-btn:not([data-variant=outlined])')
  await until(...shows('Saved views'))
})

it('a view is saved and opened without the script', { script: false }, async ({ page, open }) => {
  const send = selector => Promise.all([page.waitForNavigation(), page.click(selector)])
  await open('/admin/harbors?sort=-id')
  await page.click(menu)
  await page.type('[data-new-view] [name=name]', 'Plain one')
  await send('[data-new-view] button[type=submit]')
  assert.match(await page.$eval('[data-views-button]', button => button.innerText), /Plain one/)
})

for (const [where, options] of Object.entries({ 'a wide window': {}, 'a phone': { width: 390, height: 760, dark: true } })) {
  it(`the views' menu fits ${where}, and nothing in it is cut off`, options, async ({ page, open, click }) => {
    await open('/admin/entries')
    await click(menu)
    await page.waitForSelector('.nv-views', { visible: true })
    const cut = await page.$eval('.nv-dd-panel:has(.nv-views)', panel => {
      const edge = panel.getBoundingClientRect()
      const out = [...panel.querySelectorAll('a, button, input:not([type=hidden])')].filter(one => one.getClientRects().length && (one.getBoundingClientRect().right > edge.right || one.getBoundingClientRect().left < edge.left))
      return { window: edge.left < 0 || edge.right > innerWidth, inside: out.map(one => one.outerHTML.slice(0, 80)) }
    })
    assert.deepEqual(cut, { window: false, inside: [] })
  })
}

it('a list opens with the view chosen for it, and is left for the whole list', async ({ page, open, click, type, until }) => {
  await open('/admin/towns?sort=-name')
  await click(menu)
  await type('[data-new-view] [name=name]', 'Newest')
  await click('[data-new-view] button[type=submit]')
  await until(...shows('Newest'))
  await click(menu)
  await click('.nv-views-form [value=open_with]')
  await page.waitForSelector('.nv-views-mark')
  // From another page, by the menu.
  await open('/admin/harbors')
  await click('.nv-sidebar a[href$="/admin/towns"]')
  await until(...shows('Newest'))
  assert.match(page.url(), /sort=-name/)

  // Everything is everything, also after a search is made and taken back.
  await click(menu)
  await click('.nv-views-list li:first-child a')
  await until(...shows('Saved views'))
  await type('.nv-search-form input[type=search]', 'zzz')
  await until(() => !document.querySelector('tbody [data-select-row], tbody td[data-col]'))
  await page.keyboard.down('Control'); await page.keyboard.press('a'); await page.keyboard.up('Control')
  await page.keyboard.press('Backspace')
  await until(() => document.querySelector('tbody td[data-col]'))
  await until(...shows('Saved views'))

  await open('/admin/towns')
  await until(...shows('Newest'))
  await click(menu)
  await click('.nv-views-form [value=open_without]')
  await until(() => !document.querySelector('.nv-views-mark'))
  await open('/admin/towns')
  await until(...shows('Saved views'))
})

it('a view is shared with everyone, and not any more', async ({ page, open, click, type, until }) => {
  await open('/admin/trips')
  await click(menu)
  await type('[data-new-view] [name=name]', 'For all')
  await click('[data-new-view] button[type=submit]')
  await until(...shows('For all'))
  const marks = () => page.$$eval('.nv-views-mark', found => found.map(one => one.textContent))
  for (const [what, then] of [['share', ['Shared']], ['unshare', []]]) {
    await click(menu)
    await Promise.all([page.waitForNavigation(), click(`.nv-views-form [value=${what}]`)])
    assert.deepEqual(await marks(), then)
  }
})
