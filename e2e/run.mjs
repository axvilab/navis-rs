// Starts the panel of this directory on a new database and runs the tests of `tests` in Chrome.
//
//   cargo build -p e2e && node e2e/run.mjs [words of a test's name]
//
// E2E_BIN is the built panel, CHROME the browser, PUPPETEER the path to puppeteer-core.
import { report } from './coverage.mjs'
import { spawn, spawnSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const target = process.env.CARGO_TARGET_DIR || join(here, '../target')
const bin = resolve(process.env.E2E_BIN || join(target, 'debug/e2e'))
if (!existsSync(bin)) {
  console.error(`No panel at ${bin}: run \`cargo build -p e2e\`, or say where it is in E2E_BIN.`)
  process.exit(1)
}

const freePort = () => new Promise(done => {
  const server = createServer().listen(0, '127.0.0.1', () => {
    const { port } = server.address()
    server.close(() => done(port))
  })
})
const [port, topPort] = [await freePort(), await freePort()]
const root = mkdtempSync(join(tmpdir(), 'navis-e2e-'))
mkdirSync(join(root, 'storage/app'), { recursive: true })
writeFileSync(join(root, '.env'), [
  'APP_ENV=local', 'APP_DEBUG=true', `APP_KEY=base64:${randomBytes(32).toString('base64')}`,
  'DATABASE_URL=sqlite://storage/app/database.sqlite?mode=rwc', 'SERVER_HOST=127.0.0.1', `SERVER_PORT=${port}`,
  'MAIL_MAILER=log', 'SESSION_DRIVER=file', 'QUEUE_CONNECTION=database', '',
].join('\n'))

const address = `http://127.0.0.1:${port}`
let server
let worker
// The same panel with its menu on top.
let top
const topAddress = `http://127.0.0.1:${topPort}`
let code = 1
try {
  for (const command of [['migrate', '--force'], ['db:seed', '--force']]) {
    const ran = spawnSync(bin, command, { cwd: root, encoding: 'utf8' })
    if (ran.status !== 0) throw new Error(`${command.join(' ')} failed:\n${ran.stdout}${ran.stderr}`)
  }
  let said = ''
  server = spawn(bin, [], { cwd: root })
  worker = spawn(bin, ['queue:work', '--sleep=1'], { cwd: root, stdio: 'ignore' })
  top = spawn(bin, [], { cwd: root, stdio: 'ignore', env: { ...process.env, SERVER_PORT: String(topPort), E2E_LAYOUT: 'top' } })
  for (const out of [server.stdout, server.stderr]) out.on('data', text => { said += text })
  const until = Date.now() + 15000
  const answers = at => fetch(`${at}/admin/login`).then(answer => answer.ok, () => false)
  while (!(await answers(address)) || !(await answers(topAddress))) {
    if (Date.now() > until || server.exitCode !== null) throw new Error(`The panel didn't start:\n${said}`)
    await new Promise(done => setTimeout(done, 100))
  }
  const tests = readdirSync(join(here, 'tests')).filter(name => name.endsWith('.test.mjs')).map(name => join(here, 'tests', name))
  const only = process.argv.slice(2).join(' ')
  const args = ['--test', '--test-concurrency=3', '--test-timeout=60000', ...(only ? [`--test-name-pattern=${only}`] : []), ...tests]
  const env = { ...process.env, E2E_URL: address, E2E_TOP_URL: topAddress, E2E_SHOTS: process.env.E2E_SHOTS || join(root, 'shots') }
  // `E2E_COVERAGE=1` says at the end how much of the panel's script the tests ran.
  if (env.E2E_COVERAGE) mkdirSync(env.E2E_COVERAGE = join(root, 'coverage'))
  code = await new Promise(done => spawn(process.execPath, args, { stdio: 'inherit', env }).on('exit', done))
  if (env.E2E_COVERAGE) await report(env.E2E_COVERAGE, address)
  if (code !== 0 && /panicked|ERROR/.test(said)) console.error(said.split('\n').filter(line => /panicked|ERROR/.test(line)).join('\n'))
} catch (error) {
  console.error(error.message)
} finally {
  server?.kill()
  worker?.kill()
  top?.kill()
  rmSync(root, { recursive: true, force: true })
}
process.exit(code ?? 1)
