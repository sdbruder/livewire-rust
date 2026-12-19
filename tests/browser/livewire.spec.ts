import { expect, test, type Page } from '@playwright/test'

// A page that reports a console error fails its test: the vendored client is expected to run clean.
async function watchConsole(page: Page): Promise<string[]> {
  const errors: string[] = []
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text())
  })
  page.on('pageerror', (error) => errors.push(error.message))

  return errors
}

test('the counter increments without reloading', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/counter')
  await expect(page.locator('[data-count]')).toHaveText('5')

  await page.locator('[data-increment]').click()

  await expect(page.locator('[data-count]')).toHaveText('6')
  await expect(page.locator('[data-doubled]')).toHaveText('doubled: 12')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the step field updates on every keystroke', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/counter')
  await page.locator('[data-step]').fill('4')
  await page.locator('[data-increment]').click()

  await expect(page.locator('[data-count]')).toHaveText('9')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a registered gate lets its action run', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/counter')
  await expect(page.locator('[data-count]')).toHaveText('5')

  await page.locator('[data-gated-live]').click()
  await expect(page.locator('[data-count]')).toHaveText('6')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('component locations and namespaces drive view lookup', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/config-paths')
  await expect(page.locator('[data-alt-include]')).toBeVisible()
  await expect(page.locator('[data-alternate-count]')).toHaveText('0')
  await expect(page.locator('[data-namespace-count]')).toHaveText('0')

  await page.locator('[data-alternate-increment]').click()
  await expect(page.locator('[data-alternate-count]')).toHaveText('1')
  await page.locator('[data-namespace-increment]').click()
  await expect(page.locator('[data-namespace-count]')).toHaveText('1')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a view in a counting-emoji directory renders', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/folder-view')
  await expect(page.locator('[data-folder-count]')).toHaveText('0')

  await page.locator('[data-folder-increment]').click()
  await expect(page.locator('[data-folder-count]')).toHaveText('1')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a view file named with the counting emoji renders by its plain name', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/emoji-view')
  await expect(page.locator('[data-emoji-count]')).toHaveText('0')

  await page.locator('[data-emoji-increment]').click()
  await expect(page.locator('[data-emoji-count]')).toHaveText('1')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a view found as the directory index renders', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/index-view')
  await expect(page.locator('[data-index-view]')).toContainText('yes')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('an island action renders only the island it targets', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/islands')
  await expect(page.locator('[data-shared]')).toHaveText('0')
  await expect(page.locator('[data-a-count]')).toHaveText('0')
  await expect(page.locator('[data-b-count]')).toHaveText('0')
  await expect(page.locator('[data-always-count]')).toHaveText('0')
  await expect(page.locator('[data-outer-count]')).toHaveText('0')
  await expect(page.locator('[data-inner-count]')).toHaveText('0')
  await expect(page.locator('[data-label]')).toHaveText('0')

  // The lazy island shows its placeholder until it scrolls into view.
  await expect(page.locator('[data-lazy-placeholder]')).toHaveCount(1)
  await expect(page.locator('[data-lazy-content]')).toHaveCount(0)
  await page.locator('[data-lazy-placeholder]').scrollIntoViewIfNeeded()
  await expect(page.locator('[data-lazy-content]')).toBeVisible()
  await expect(page.locator('[data-lazy-count]')).toHaveText('0')
  await expect(page.locator('[data-lazy-placeholder]')).toHaveCount(0)

  // An island action updates A alone: B, the always island, the shared text, and the nested
  // islands keep the markup they had.
  await page.locator('[data-a-inc]').click()
  await expect(page.locator('[data-a-count]')).toHaveText('1')
  await expect(page.locator('[data-b-count]')).toHaveText('0')
  await expect(page.locator('[data-always-count]')).toHaveText('0')
  await expect(page.locator('[data-shared]')).toHaveText('0')

  // A full update skips islands unless they are always.
  await page.locator('[data-outside-inc]').click()
  await expect(page.locator('[data-shared]')).toHaveText('2')
  await expect(page.locator('[data-always-count]')).toHaveText('2')
  await expect(page.locator('[data-a-count]')).toHaveText('1')
  await expect(page.locator('[data-b-count]')).toHaveText('0')

  // A nested island updates alone: its parent keeps its markup.
  await page.locator('[data-inner-inc]').click()
  await expect(page.locator('[data-inner-count]')).toHaveText('3')
  await expect(page.locator('[data-outer-count]')).toHaveText('0')

  // Two islands with one name update together.
  await expect(page.locator('[data-pair-1]')).toHaveText('0')
  await expect(page.locator('[data-pair-2]')).toHaveText('0')
  await page.locator('[data-pair-refresh]').click()
  await expect(page.locator('[data-pair-1]')).toHaveText('3')
  await expect(page.locator('[data-pair-2]')).toHaveText('3')

  // A skip island shows its placeholder until an action targets it.
  await expect(page.locator('[data-skip-placeholder]')).toHaveCount(1)
  await expect(page.locator('[data-skip-content]')).toHaveCount(0)
  await page.locator('[data-skip-refresh]').click()
  await expect(page.locator('[data-skip-content]')).toHaveText('Details: 3')
  await expect(page.locator('[data-skip-placeholder]')).toHaveCount(0)

  // A `with:` value is a local for the island; a call can override it.
  await page.locator('[data-label-refresh]').click()
  await expect(page.locator('[data-label]')).toHaveText('3')
  await page.locator('[data-label-runtime]').click()
  await expect(page.locator('[data-label]')).toHaveText('runtime')

  // A streamed island frame renders while the action runs.
  await page.locator('[data-feed-stream]').click()
  await expect(page.locator('[data-feed]')).toHaveText('Feed: 4')

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a nested placeholder renders and memo.islands lists the islands in source order', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/islands')

  const islands = await page.evaluate(() => {
    const element = document.querySelector('[wire\\:id]') as HTMLElement
    const snapshot = JSON.parse(element.getAttribute('wire:snapshot')!)
    return snapshot.memo.islands as { name: string; token: string }[]
  })
  expect(islands.map((island) => island.name)).toEqual([
    'a',
    'b',
    'always',
    'outer',
    'inner',
    'pair',
    'pair',
    'labels',
    'details',
    'feed',
    'lazy',
    'nested-placeholder',
  ])
  expect(islands.every((island) => island.token.length > 0)).toBe(true)

  // The placeholder nested inside a conditional renders with the component's data, then loads.
  await expect(page.locator('[data-nested-placeholder]')).toHaveText('nested loading 0')
  await expect(page.locator('[data-nested-content]')).toHaveCount(0)
  await page.locator('[data-nested-placeholder]').scrollIntoViewIfNeeded()
  await expect(page.locator('[data-nested-content]')).toBeVisible()
  await expect(page.locator('[data-nested-count]')).toHaveText('0')
  await expect(page.locator('[data-nested-placeholder]')).toHaveCount(0)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a lazy component loads its view after the placeholder', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/deferred')

  // The first response is the placeholder; the browser's load fills it in.
  await expect(page.locator('[data-title]')).toHaveText('Late')

  // The real view's blocks did not exist at the placeholder, so they arrive with the lazy render.
  const counter = (name: string) =>
    page.evaluate((key) => {
      const value = Reflect.get(window, key)
      return typeof value === 'number' ? value : 0
    }, name)
  await expect.poll(() => counter('__deferredScripts')).toBe(1)
  await expect.poll(() => counter('__deferredAssets')).toBe(1)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a computed value is cached and lazy rows resolve before the render', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/cached')
  await expect(page.locator('[data-cached-label]')).toHaveText('evaluation-1')
  await expect(page.locator('[data-persisted-label]')).toHaveText('persisted-1')
  await expect(page.locator('[data-tagged-cache-label]')).toHaveText('tagged-1')
  await expect(page.locator('[data-tagged-persisted-label]')).toHaveText('tagged-persisted-1')
  await expect(page.locator('[data-lazy-one-empty]')).toBeVisible()

  // The first update computes both values once and stores them; the rows load in the same request.
  await page.locator('[data-load]').click()
  await expect(page.locator('[data-cached-label]')).toHaveText('evaluation-2')
  await expect(page.locator('[data-persisted-label]')).toHaveText('persisted-2')
  await expect(page.locator('[data-tagged-cache-label]')).toHaveText('tagged-2')
  await expect(page.locator('[data-tagged-persisted-label]')).toHaveText('tagged-persisted-2')
  await expect(page.locator('[data-lazy-one]')).toHaveText('Why this example exists')
  await expect(page.locator('[data-lazy-many]')).toHaveCount(2)

  // The second update reads the cached values: no counter moves.
  await page.locator('[data-refresh]').click()
  await expect(page.locator('[data-cached-label]')).toHaveText('evaluation-2')
  await expect(page.locator('[data-persisted-label]')).toHaveText('persisted-2')
  await expect(page.locator('[data-tagged-cache-label]')).toHaveText('tagged-2')
  await expect(page.locator('[data-tagged-persisted-label]')).toHaveText('tagged-persisted-2')
  await expect(page.locator('[data-lazy-one]')).toHaveText('Why this example exists')

  // Flushing the shared tag invalidates both tagged values and leaves the untagged ones alone.
  await page.locator('[data-flush-posts]').click()
  await expect(page.locator('[data-cached-label]')).toHaveText('evaluation-2')
  await expect(page.locator('[data-persisted-label]')).toHaveText('persisted-2')
  await expect(page.locator('[data-tagged-cache-label]')).toHaveText('tagged-3')
  await expect(page.locator('[data-tagged-persisted-label]')).toHaveText('tagged-persisted-3')

  // The flushed values are now cached under the new tag generation.
  await page.locator('[data-refresh]').click()
  await expect(page.locator('[data-tagged-cache-label]')).toHaveText('tagged-3')
  await expect(page.locator('[data-tagged-persisted-label]')).toHaveText('tagged-persisted-3')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a deferred page renders a placeholder, then its body', async ({ page }) => {
  const errors = await watchConsole(page)

  const response = await page.goto('/livewire/page-deferred')
  const initial = await response!.text()
  expect(initial, 'the document carries the placeholder').toContain('data-placeholder')
  expect(initial, 'the placeholder asks for the lazy load').toContain('wire:init="__lazyLoad"')
  expect(initial, 'the body is not in the document').not.toContain('data-page-deferred')

  await expect(page.locator('[data-deferred-page-title]')).toHaveText('A deferred page')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('an island re-renders alone', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/ticker')
  await expect(page.locator('[data-count]')).toHaveText('0')

  await page.locator('[data-tick]').click()

  await expect(page.locator('[data-count]')).toHaveText('1')
  await expect(page.locator('[data-tick]')).toBeVisible()
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a model reference renders the row its action names', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/post-card')
  await expect(page.locator('[data-empty]')).toBeVisible()

  await page.locator('[data-load]').click()

  await expect(page.locator('[data-title]')).toHaveText('Why this example exists')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a reactive child renders when its parent moves the prop', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/nested')
  await expect(page.locator('[data-child-step]')).toHaveText('0')

  await page.locator('[data-bump]').click()

  await expect(page.locator('[data-child-step]')).toHaveText('1')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a bare legacy model field starts empty and round-trips a row', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/model-shapes')
  await expect(page.locator('[data-direct-one]')).toHaveText('default')

  // The first update carries the default row without a key; it must not 404.
  await page.locator('[data-swap]').click()
  await expect(page.locator('[data-many-title]')).toHaveText('Two tables, one eager load')
  await expect(page.locator('[data-direct-one]')).toHaveText('default')

  // A real row crosses by key and survives the next update.
  await page.locator('[data-load-one]').click()
  await expect(page.locator('[data-direct-one]')).toHaveText('Why this example exists')

  await page.locator('[data-choose]').click()
  await expect(page.locator('[data-maybe-title]')).toHaveText('Why this example exists')
  await expect(page.locator('[data-direct-one]')).toHaveText('Why this example exists')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the podcast example filters by a URL-bound search', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/examples/podcast')
  await expect(page.locator('[data-podcast-episode]')).toHaveCount(4)
  await expect(page.locator('[data-podcast-episode]').first()).toContainText('How to Finish Things')

  await page.locator('[data-podcast-search]').fill('finish')
  await expect(page.locator('[data-podcast-episode]')).toHaveCount(1)
  await expect(page.locator('[data-podcast-episode]')).toContainText('How to Finish Things')
  await expect(page).toHaveURL(/\?search=finish/)

  await page.locator('[data-podcast-search]').fill('zzz')
  await expect(page.locator('[data-podcast-empty]')).toHaveText('No results found.')
  await expect(page.locator('[data-podcast-episode]')).toHaveCount(0)

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('an action streams its output into the page', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/streamer')
  await expect(page.locator('[data-log]')).toBeEmpty()

  await page.locator('[data-run]').click()

  await expect(page.locator('[data-log] [data-line]')).toHaveCount(3, { timeout: 10_000 })
  await expect(page.locator('[data-log]')).toContainText('three')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a streamed frame arrives while its action is still running', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/streamer')
  await page.locator('[data-run-slow]').click()

  const lines = page.locator('[data-log] [data-line]')
  await expect(lines).toHaveCount(1, { timeout: 10_000 })

  // The action sleeps between frames, so a buffered response would deliver all three at once.
  await page.waitForTimeout(300)
  expect(await lines.count(), 'the first frame arrived before the action finished').toBe(1)

  await expect(lines).toHaveCount(3, { timeout: 10_000 })
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('an over-size upload shows its error', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/upload')
  await page.locator('[data-file]').setInputFiles({
    name: 'big.txt',
    mimeType: 'text/plain',
    buffer: Buffer.alloc(13 * 1024 * 1024, 'x'),
  })

  await expect(page.locator('[data-error]')).toContainText('kilobytes', {
    timeout: 20_000,
  })
  // The browser reports the upload endpoint's 422 as a network console message; that is the
  // response the error UI is built from.
  expect(
    errors.filter((error) => !error.includes('422')),
    'the page logs no unexpected console errors',
  ).toEqual([])
})

test('an image upload gets a signed preview', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/upload')
  await page.locator('[data-file]').setInputFiles({
    name: 'pixel.png',
    mimeType: 'image/png',
    buffer: Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
      'base64',
    ),
  })

  const preview = page.locator('[data-preview]')
  await expect(preview).toBeVisible({ timeout: 10_000 })
  const src = await preview.getAttribute('src')
  expect(src, 'the preview URL is signed').toContain('signature=')
  const response = await page.request.get(src!)
  expect(response.status(), 'the signed preview is served').toBe(200)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a stream reaches an element and a ref target', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/streamer')
  await page.locator('[data-run-targets]').click()

  await expect(page.locator('[data-target-content]')).toHaveText('element', { timeout: 10_000 })
  await expect(page.locator('[data-ref-content]')).toHaveText('ref')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('wire:navigate hands a non-HTML response to the browser', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/page-demo')
  await page.evaluate(() => {
    const link = document.createElement('a')
    link.id = 'plain-text-link'
    link.href = '/plain-text'
    link.setAttribute('wire:navigate', '')
    link.textContent = 'plain'
    document.body.appendChild(link)
  })
  await page.locator('#plain-text-link').click()

  await expect(page).toHaveURL(/\/plain-text$/)
  expect(await page.evaluate(() => document.contentType)).toBe('text/plain')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a file uploads through the signed URL', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/upload')
  await page.locator('[data-file]').setInputFiles({
    name: 'note.txt',
    mimeType: 'text/plain',
    buffer: Buffer.from('hello from the browser'),
  })

  // The field holds the temporary file the server stored.
  await expect(page.locator('[data-photo]')).toContainText('.txt', { timeout: 10_000 })
  expect(errors, 'the page logs no console errors').toEqual([])
})
