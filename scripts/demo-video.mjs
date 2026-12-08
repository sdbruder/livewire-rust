// Records a demo of the live lab: the task board's async search, the podcast, and a stream.
//
//   node scripts/demo-video.mjs
//
// The Playwright video lands in artifacts/demo/; scripts/demo-video.sh adds the title and end
// cards and writes artifacts/livewire-rust-demo.mp4.

import { mkdir } from 'node:fs/promises'
import { chromium } from 'playwright'

const base = process.env.DEMO_BASE ?? 'https://live.livewirerust.com'
const out = 'artifacts/demo'
await mkdir(out, { recursive: true })

const browser = await chromium.launch()
const context = await browser.newContext({
  viewport: { width: 1280, height: 720 },
  deviceScaleFactor: 1,
  recordVideo: { dir: out, size: { width: 1280, height: 720 } },
})
const page = await context.newPage()

const pause = (ms) => page.waitForTimeout(ms)

// The landing page: the hero and the first example.
await page.goto(`${base}/`)
await page.waitForTimeout(2500)
await page.mouse.wheel(0, 520)
await pause(1800)

// The task board: the async search filters the rows before the render.
await page.goto(`${base}/examples/task-board`)
await page.waitForSelector('[data-task-board]')
await pause(1200)
await page.fill('[data-search]', 'work')
await pause(1600)
await page.fill('[data-search]', '')
await pause(900)
await page.selectOption('[data-sort]', 'title')
await pause(1500)

// The podcast: the URL-bound search and the computed list.
await page.goto(`${base}/examples/podcast`)
await page.waitForTimeout(1200)
const podcast = page.locator('input').first()
await podcast.fill('work')
await pause(1500)

// A streamed action: the frames arrive before the final render.
await page.goto(`${base}/examples/streamer`)
await page.waitForTimeout(1000)
const run = page.locator('button').first()
await run.click()
await pause(3200)

const video = page.video()
await context.close()
await browser.close()

console.log(await video.path())
