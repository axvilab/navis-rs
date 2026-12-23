// Takes the pictures of the README from the demo.
//
//   PUPPETEER=<path to puppeteer-core> node demo/pictures.cjs [name ...]
//
// The demo must be running with its data fresh; ADDRESS says where, CHROME which browser.
const path = require('path')
const puppeteer = require(process.env.PUPPETEER || 'puppeteer-core')

const address = process.env.ADDRESS || 'http://127.0.0.1:8095'
const folder = path.join(__dirname, '../docs/screenshots')
const products = '/admin/products'
const phone = { width: 390, height: 844, isMobile: true, hasTouch: true }

// `open` runs before the picture is taken.
const pictures = [
  { file: 'products-light', page: products },
  { file: 'products-dark', page: products, theme: 'dark' },
  { file: 'record-light', page: '/admin/customers/1' },
  { file: 'record-dark', page: '/admin/customers/1', theme: 'dark' },
  { file: 'dashboard-light', page: '/admin' },
  { file: 'orders', page: '/admin/orders?group=customer' },
  { file: 'form', page: '/admin/orders/1/edit', open: tab('Products') },
  { file: 'create', page: products, open: create },
  { file: 'slide-over', page: products, open: fromMenu('Edit') },
  { file: 'action', page: products, open: restock },
  { file: 'bulk', page: products, open: select(3) },
  { file: 'filters', page: products, open: filter('Price') },
  { file: 'columns', page: products, open: press('.nv-table-tools summary[aria-label="Columns"]') },
  { file: 'density', page: products, density: 'compact', open: press('summary.nv-avatar-button') },
  { file: 'phone-list', page: products, size: phone },
  { file: 'phone-menu', page: products, size: phone, open: press('[data-sidebar-toggle]') },
  { file: 'phone-form', page: '/admin/products/1/edit', size: phone },
  // Last: the session remembers a list's search and the language for the ones after them.
  { file: 'empty', page: `${products}?search=lighthouse&status=active` },
  { file: 'language', page: `${products}?status=active,draft`, language: 'uk' },
]

// Long enough for a dialog to come and settle.
function pause(time = 700) {
  return new Promise((done) => setTimeout(done, time))
}

async function clickOn(page, selector, text) {
  const found = await page.evaluateHandle(
    (selector, text) => {
      const shown = (element) => element.getClientRects().length > 0
      return [...document.querySelectorAll(selector)].find((element) => shown(element) && (!text || element.textContent.trim().startsWith(text)))
    },
    selector,
    text,
  )
  if (!found.asElement()) throw new Error(`nothing to click: ${selector} ${text || ''}`)
  await found.asElement().click()
  await pause()
}

async function leave(page) {
  await page.mouse.move(0, 0)
  await pause(300)
}

function press(selector) {
  return async (page) => {
    await clickOn(page, selector)
    await leave(page)
  }
}

function tab(name) {
  return async (page) => {
    await clickOn(page, '[role=tab]', name)
    await leave(page)
  }
}

function fromMenu(name) {
  return async (page) => {
    await clickOn(page, 'tr[data-key] .nv-row-actions summary')
    await clickOn(page, '[role=menuitem]', name)
    await leave(page)
  }
}

function select(count) {
  return async (page) => {
    for (let row = 0; row < count; row++) await (await page.$$('[data-select-row]'))[row].click()
    await leave(page)
  }
}

function filter(name) {
  return async (page) => {
    await clickOn(page, '#nv-filter-menu > summary')
    await clickOn(page, '[data-filter-open]', name)
    await leave(page)
  }
}

// Types into the field a dialog labels so.
async function fill(page, label, text) {
  const field = await page.evaluateHandle((label) => {
    const found = [...document.querySelectorAll('dialog label')].find((element) => element.textContent.trim().startsWith(label))
    return found && document.getElementById(found.htmlFor)
  }, label)
  if (!field.asElement()) throw new Error(`no field: ${label}`)
  await field.asElement().type(text)
}

async function restock(page) {
  await fromMenu('Restock')(page)
  await fill(page, 'Quantity', '24')
  await fill(page, 'Note', 'Delivery from Harbor Marine')
}

async function create(page) {
  await clickOn(page, 'a', 'Create product')
  await page.type('dialog [name=name]', 'Bronze porthole M')
  await fill(page, 'Price', '189.50')
  await fill(page, 'Cost', '112')
  await fill(page, 'Stock', '40')
  await clickOn(page, 'dialog .nv-control:has([name=sku]) button')
  await leave(page)
}

async function signIn(page) {
  await page.goto(`${address}/admin/login`, { waitUntil: 'networkidle0' })
  await page.evaluate(() => document.querySelectorAll('[name=email], [name=password]').forEach((input) => (input.value = '')))
  await page.type('[name=email]', 'demo@example.com')
  await page.type('[name=password]', 'demo')
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle0' }), page.click('form button[type=submit]')])
}

async function take(page, picture) {
  await page.setViewport({ width: 1440, height: 900, ...picture.size, deviceScaleFactor: 2 })
  await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: picture.theme || 'light' }])
  if (picture.language || picture.density) await page.evaluate(choose, picture.language, picture.density)
  const answer = await page.goto(address + picture.page, { waitUntil: 'networkidle0' })
  if (!answer.ok()) throw new Error(`${picture.page} answers ${answer.status()}`)
  if (picture.open) await picture.open(page)

  await page.screenshot({ path: path.join(folder, `${picture.file}.png`) })
  console.log(picture.file)
}

// Sends the user menu's own forms.
async function choose(language, density) {
  const send = async (name, value) => {
    const button = document.querySelector(`button[name="${name}"][value="${value}"]`)
    const form = button.form
    const body = new URLSearchParams(new FormData(form))
    body.set(name, value)
    await fetch(form.action, { method: 'POST', body })
  }
  if (language) await send('lang', language)
  if (density) await send('density', density)
}

async function main() {
  const wanted = process.argv.slice(2)
  const browser = await puppeteer.launch({
    executablePath: process.env.CHROME || '/usr/bin/google-chrome',
    headless: 'new',
    args: ['--hide-scrollbars'],
  })
  const [first] = await browser.pages()
  await signIn(first)
  const cookies = await browser.cookies()
  for (const picture of pictures.filter((picture) => !wanted.length || wanted.includes(picture.file))) {
    // A visit of its own for each: what one chooses, the next doesn't see.
    const visit = await browser.createBrowserContext()
    await visit.setCookie(...cookies)
    const page = await visit.newPage()
    await page.goto(`${address}/admin`, { waitUntil: 'networkidle0' })
    await take(page, picture)
    await visit.close()
  }
  await browser.close()
}

main().catch((error) => {
  console.error(error)
  process.exit(1)
})
