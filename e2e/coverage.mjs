// How much of the panel's script the tests ran, by its parts, and the functions none of them ran.
import { randomUUID } from 'node:crypto'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// How often a page is asked what it ran since the last time, in milliseconds.
const OFTEN = 50

// Notes in `folder` what `page` runs, until the function it gives is called. Chrome forgets a page's
// scripts as it leaves it, and doesn't answer while it does, so it is asked all along.
export async function measure(page, folder) {
  const chrome = await page.createCDPSession()
  await chrome.send('Profiler.enable')
  await chrome.send('Profiler.startPreciseCoverage', { callCount: true, detailed: true })
  const ran = []
  const note = async () => {
    const { result } = await chrome.send('Profiler.takePreciseCoverage')
    ran.push(...result.filter(script => script.url.includes('/navis.js')))
  }
  let ended = false
  const asking = (async () => {
    while (!ended) {
      await note().catch(() => {})
      await new Promise(done => setTimeout(done, OFTEN))
    }
  })()
  return async () => {
    ended = true
    await asking
    await note()
    writeFileSync(join(folder, `${randomUUID()}.json`), JSON.stringify(ran))
  }
}

export async function report(folder, address) {
  let text
  let ran
  for (const file of readdirSync(folder)) {
    for (const script of JSON.parse(readFileSync(join(folder, file), 'utf8'))) {
      if (text === undefined) {
        text = await fetch(new URL(script.url, address)).then(answer => answer.text())
        ran = new Uint8Array(text.length)
      }
      // What is inside comes after what it is in, and says of its part.
      const here = new Uint8Array(text.length)
      for (const { ranges } of script.functions) {
        for (const { startOffset, endOffset, count } of ranges) here.fill(count ? 1 : 0, startOffset, endOffset)
      }
      here.forEach((one, at) => { ran[at] |= one })
    }
  }
  if (text === undefined) return
  const share = (from, to) => {
    let [all, done] = [0, 0]
    for (let at = from; at < to; at++) {
      if (/\s/.test(text[at])) continue
      all += 1
      done += ran[at]
    }
    return Math.floor(100 * done / all)
  }
  const starts = [...text.matchAll(/NavisParts\.push\(function (\w+)\(/g)]
  const parts = starts.map((part, at) => {
    const [from, to] = [part.index, starts[at + 1]?.index ?? text.length]
    const inside = [...text.slice(from, to).matchAll(/function (\w+)\([^)]*\) \{/g)]
    const missed = inside.filter(one => !ran[from + one.index + one[0].length]).map(one => one[1])
    return { name: part[1], percent: share(from, to), missed }
  })
  console.log(`\nThe tests ran ${share(0, text.length)}% of the panel's script.`)
  for (const { name, percent, missed } of parts.sort((one, other) => one.percent - other.percent)) {
    console.log(`${String(percent).padStart(4)}%  ${name}${missed.length ? `: ${missed.join(', ')}` : ''}`)
  }
}
