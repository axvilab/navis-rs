import assert from 'node:assert/strict'
import { createHmac } from 'node:crypto'
import { it } from './browser.mjs'

// The code an authenticator app shows now for `key`.
function codeOf(key) {
  const letters = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
  const bits = [...key].map(letter => letters.indexOf(letter).toString(2).padStart(5, '0')).join('')
  const secret = Buffer.from(bits.match(/.{8}/g).map(byte => parseInt(byte, 2)))
  const step = Buffer.alloc(8)
  step.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000)))
  const hash = createHmac('sha1', secret).update(step).digest()
  const at = hash[19] & 15
  return String((hash.readUInt32BE(at) & 0x7fffffff) % 1e6).padStart(6, '0')
}

it('a phone is set up in the profile and asked for at the next sign-in', { guest: true, height: 1400 }, async ({ page, open, click, type }) => {
  const enter = () => Promise.all([page.waitForNavigation(), page.keyboard.press('Enter')])
  const signIn = async () => {
    await open('/admin/login')
    await type('#nv-email', 'phone@example.com')
    await type('#nv-password', 'e2e-password')
    await enter()
  }
  const inForm = name => `form:has([name=_form][value=${name}]) input:not([type=hidden])`

  await signIn()
  await open('/admin/profile')
  await type(inForm('two-factor-set-up'), 'e2e-password')
  await enter()
  // The QR code is drawn, and big enough for a camera.
  const drawn = await page.$eval('.nv-qr-code svg', svg => svg.getBoundingClientRect().width)
  assert.ok(drawn >= 160, `the QR code is ${drawn}px wide`)
  const key = await page.$$eval('.nv-entry dd', all => all.map(one => one.innerText.trim()).find(text => /^[A-Z2-7]{16,}$/.test(text)))
  await type(inForm('two-factor-turn-on'), codeOf(key))
  await enter()
  const codes = await page.$$eval('.nv-recovery-codes code', all => all.map(one => one.innerText))
  assert.equal(codes.length, 8)

  await page.deleteCookie(...await page.cookies())
  await signIn()
  assert.equal(new URL(page.url()).pathname, '/admin/two-factor-challenge')
  // The cursor is in the field already.
  await page.keyboard.type(codes[0])
  await enter()
  assert.equal(new URL(page.url()).pathname, '/admin/')
  await open('/admin/profile')
  await click('details:has([value=two-factor-turn-off]) summary')
  await type(inForm('two-factor-turn-off'), 'not it')
  await enter()
  // It came back open, with what is wrong in sight.
  await page.waitForSelector('details[open]:has([value=two-factor-turn-off]) .nv-field-error', { visible: true })
})
