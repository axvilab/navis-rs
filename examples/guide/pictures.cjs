// Takes the pictures of the documentation from the guide's panel, light and dark.
//
//   PUPPETEER=<path to puppeteer-core> node examples/guide/pictures.cjs [name ...]
//
// The panel must be running with its data seeded; ADDRESS says where, CHROME which browser.
const fs = require('fs')
const path = require('path')
const puppeteer = require(process.env.PUPPETEER || 'puppeteer-core')

const address = process.env.ADDRESS || 'http://127.0.0.1:8096'
const docs = path.join(__dirname, '../../docs')
const product = '/admin/products/1/edit'
const voyage = '/admin/voyages/1/edit'
const kit = '/admin/kits/1/edit'
const booking = '/admin/bookings/1/edit'

// `fields` are the form's fields in the picture, one under another; the rest of the page is hidden.
// `open` runs before it is taken, and `below` is the room for what then hangs under the fields.
// Without `fields` the picture is the whole page, as wide as a laptop's.
const pictures = [
  { file: 'start/sign-in', page: '/admin/login', guest: true },
  { file: 'start/suppliers', page: '/admin/suppliers' },
  { file: 'start/page', page: '/admin/fleet' },
  { file: 'start/supplier-form', page: '/admin/suppliers/1/edit' },
  { file: 'table/table', page: '/admin/shipments', height: 720 },
  { file: 'table/filters', page: '/admin/shipments?status=at_sea', open: click('[data-filter-chip=status] summary') },
  { file: 'table/groups', page: '/admin/shipments?group=status', height: 900 },
  { file: 'form/sections', page: '/admin/shipments/1/edit', height: 800 },
  { file: 'form/tabs', page: '/admin/tabbed-shipments/1/edit', height: 560 },
  { file: 'form/steps', page: '/admin/stepped-shipments/create', height: 560 },
  { file: 'form/drawer', page: '/admin/tabbed-shipments', open: edit(6) },
  { file: 'fields/text', page: voyage, fields: ['name'] },
  { file: 'fields/textarea', page: voyage, fields: ['cargo'] },
  { file: 'fields/markdown', page: voyage, fields: ['report'], column: 640 },
  { file: 'fields/number', page: voyage, fields: ['crew', 'distance'] },
  { file: 'fields/money', page: voyage, fields: ['freight_cents'] },
  { file: 'fields/dates', page: voyage, fields: ['departs_on', 'boards_at', 'arrives_at'] },
  { file: 'fields/calendar', page: voyage, fields: ['departs_on'], open: calendar('departs_on'), below: 340 },
  { file: 'fields/file-empty', page: '/admin/kits/create', fields: ['photo'] },
  { file: 'fields/file', page: kit, fields: ['photo'] },
  { file: 'fields/files', page: kit, fields: ['gallery'] },
  { file: 'fields/words', page: kit, fields: ['tags'] },
  { file: 'fields/rows', page: kit, fields: ['contents'], column: 640 },
  { file: 'fields/pairs', page: kit, fields: ['specs'], column: 640 },
  { file: 'fields/record', page: kit, fields: ['supplier_id'] },
  { file: 'fields/settings-help', page: '/admin/bookings/create', fields: ['reference', 'guest'] },
  { file: 'fields/settings-disabled', page: booking, fields: ['reference'] },
  { file: 'fields/settings-condition', page: booking, fields: ['status', 'reason'] },
  { file: 'fields/switch', page: product, fields: ['is_featured'] },
  { file: 'fields/select', page: product, fields: ['category'] },
  { file: 'fields/select-search', page: product, fields: ['origin'], open: search('origin', 'po'), below: 80 },
  { file: 'fields/buttons', page: product, fields: ['status'] },
  { file: 'fields/radio', page: product, fields: ['delivery'] },
  { file: 'fields/fitting-choices', page: product, fields: ['category', 'size'] },
  { file: 'fields/fitting-choices-waiting', page: '/admin/products/create', fields: ['category', 'size'] },
  { file: 'fields/checkboxes', page: product, fields: ['finishes'] },
  { file: 'fields/select-several', page: product, fields: ['ships_to'] },
]

const width = 720
const room = 32

function search(field, text) {
  return async (page) => {
    await page.click(`#nv-field-${field} + .ts-wrapper .ts-control`)
    await pause()
    await page.keyboard.type(text, { delay: 60 })
    await pause()
  }
}

function click(selector) {
  return async (page) => {
    await page.click(selector)
    await pause()
    await page.mouse.move(0, 0)
    await pause()
  }
}

// Opens a record's form from the menu at the end of its row.
function edit(key) {
  return async (page) => {
    await page.click(`tr[data-key="${key}"] [data-dropdown-trigger]`)
    await pause()
    await page.click(`tr[data-key="${key}"] a[href$="/${key}/edit"][role=menuitem]`)
    await pause()
    await page.mouse.move(0, 0)
    await pause()
  }
}

function calendar(field) {
  return async (page) => {
    await page.click(`.nv-control:has([name=${field}]) button`)
    // Off the button, whose tooltip would show.
    await page.mouse.move(0, 0)
    await pause()
  }
}

// Long enough for a list to open and to be searched.
function pause() {
  return new Promise((done) => setTimeout(done, 500))
}

async function signIn(page) {
  await page.goto(`${address}/admin/login`, { waitUntil: 'networkidle0' })
  await page.type('[name=email]', 'demo@example.com')
  await page.type('[name=password]', 'demo')
  await Promise.all([page.waitForNavigation({ waitUntil: 'networkidle0' }), page.click('form button[type=submit]')])
}

// Leaves only the named fields, in the middle, 400 pixels wide unless the picture says: a phone shows little more than those.
function isolate(fields, column) {
  // A list's field is named `finishes[]` or `finishes[0]`.
  const control = (field) => document.querySelector(`[name="${field}"], [name^="${field}["]`)
  const grid = control(fields[0]).closest('.nv-form-grid')
  const kept = fields.map((field) => {
    let item = control(field)
    while (item.parentElement !== grid) item = item.parentElement
    return item
  })
  for (const item of grid.children) if (!kept.includes(item)) item.style.display = 'none'
  for (let parent = grid; parent !== document.body; parent = parent.parentElement) {
    for (const other of parent.parentElement.children) if (other !== parent) other.style.display = 'none'
    Object.assign(parent.parentElement.style, { display: 'block', padding: 0, margin: 0, maxWidth: 'none' })
    // The page's sheet, without the frame around it.
    Object.assign(parent.parentElement.style, { background: 'var(--nv-canvas)', borderRadius: 0, minHeight: '100vh' })
  }
  Object.assign(grid.style, {
    gridTemplateColumns: 'minmax(0, 1fr)',
    width: `${column}px`,
    margin: '0 auto',
    paddingTop: '32px',
  })
  return grid.getBoundingClientRect().bottom
}

async function take(page, picture, theme) {
  await page.emulateMediaFeatures([{ name: 'prefers-color-scheme', value: theme }])
  const answer = await page.goto(address + picture.page, { waitUntil: 'networkidle0' })
  if (!answer.ok()) throw new Error(`${picture.page} answers ${answer.status()}`)

  const bottom = picture.fields ? await page.evaluate(isolate, picture.fields, picture.column || 400) : 0
  if (picture.open) await picture.open(page)

  const [folder, name] = picture.file.split('/')
  const file = path.join(docs, folder, 'images', `${name}-${theme}.png`)
  fs.mkdirSync(path.dirname(file), { recursive: true })
  const height = Math.ceil(bottom + room + (picture.below || 0))
  await page.screenshot(picture.fields ? { path: file, clip: { x: 0, y: 0, width, height } } : { path: file })
  console.log(path.relative(docs, file))
}

async function main() {
  const wanted = process.argv.slice(2)
  const browser = await puppeteer.launch({
    executablePath: process.env.CHROME || '/usr/bin/google-chrome',
    headless: 'new',
    args: ['--hide-scrollbars'],
  })
  const page = await browser.newPage()
  const chosen = pictures.filter((picture) => !wanted.length || wanted.includes(picture.file))
  // Guests' pages first: nobody is signed in yet.
  chosen.sort((one, other) => Boolean(other.guest) - Boolean(one.guest))
  let signedIn = false
  for (const picture of chosen) {
    if (!picture.guest && !signedIn) {
      await signIn(page)
      signedIn = true
    }
    const size = picture.fields ? { width, height: 900 } : { width: 1200, height: picture.height || 640 }
    await page.setViewport({ ...size, deviceScaleFactor: 2 })
    for (const theme of ['light', 'dark']) await take(page, picture, theme)
  }
  await browser.close()
}

main().catch((error) => {
  console.error(error)
  process.exit(1)
})
