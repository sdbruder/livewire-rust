import { expect, test, type Page } from '@playwright/test'

// A page that reports a console error fails its test: the vendored client is expected to run clean.
// A global a test set, read without trusting its shape.
async function windowNumber(page: Page, name: string): Promise<number | undefined> {
  return page.evaluate((key) => {
    const value = Reflect.get(window, key)
    return typeof value === 'number' ? value : undefined
  }, name)
}

async function watchConsole(page: Page): Promise<string[]> {
  const errors: string[] = []
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text())
  })
  page.on('pageerror', (error) => errors.push(error.message))

  return errors
}

test('the lab mounts every point and logs nothing', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/lab')

  await expect(page.locator('h1')).toHaveText('Feature lab')
  await expect(page.locator('[data-point]')).toHaveCount(15)
  await expect(page.locator('.snippet')).toHaveCount(15)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a JSON action hands its value to the browser, and a render keeps it on screen', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/lab')
  const card = page.locator('[data-lab-effects]')

  await expect(card.locator('[data-effects-count]')).toHaveText('1')
  await card.locator('[data-effects-report]').click()
  await expect(card.locator('[data-effects-json]')).toContainText('"doubled":2')

  // A later render must not wipe the value the client keeps.
  await card.locator('[data-effects-bump]').click()
  await expect(card.locator('[data-effects-count]')).toHaveText('2')
  await expect(card.locator('[data-effects-json]')).toContainText('"doubled":2')

  // A renderless call changes the state and sends a snapshot, but no markup: the count it moved
  // shows up at the next render.
  await card.locator('[data-effects-quietly]').click()
  await card.locator('[data-effects-slow]').click()
  await expect(card.locator('[data-effects-count]')).toHaveText('12')
  await expect(card.locator('[data-effects-fired]')).toHaveText('1')

  await card.locator('[data-effects-celebrate]').click()
  await expect.poll(() => windowNumber(page, '__labCelebrations')).toBe(12)

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the nested child keeps its slot on repeated bumps', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/')
  const section = page.locator('[data-point="06"]')
  await expect(section.locator('[data-child-step]')).toHaveText('0')

  await section.locator('[data-bump]').click()
  await expect(section.locator('[data-child-step]')).toHaveText('1')
  await section.locator('[data-bump]').click()
  await expect(section.locator('[data-child-step]')).toHaveText('2')
  await expect(section.locator('[data-slot-content]')).toHaveText('from the parent')

  // A failed update would open the client's error dialog over the page.
  await expect(page.locator('#livewire-error')).toHaveCount(0)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the teleported dialog mounts on the body', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/lab')
  await page.locator('[data-teleport-toggle]').click()

  const dialog = page.locator('body > [data-teleport-dialog]')
  await expect(dialog).toBeVisible()
  await dialog.locator('[data-teleport-input]').fill('hello')
  await dialog.locator('[data-teleport-send]').click()

  await expect(page.locator('[data-teleport-sent]')).toHaveText('hello')
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the island ticks in place, and each counter runs its script', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/lab')

  const ticker = page.locator('[data-point="08"]')
  await expect(ticker.locator('[data-count]')).toHaveText('0')
  await page.locator('[data-tick]').click()
  await expect(ticker.locator('[data-count]')).toHaveText('1')

  expect(await windowNumber(page, '__counterScripts')).toBe(3)
  expect(await windowNumber(page, '__labAssets')).toBe(1)

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the lab follows the colour scheme, including its code blocks', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/')
  await page.emulateMedia({ colorScheme: 'light' })
  await expect(page.locator('.snippet .snippet-light').first()).toBeVisible()
  await expect(page.locator('.snippet .snippet-dark').first()).toBeHidden()
  const light = await page.evaluate(() => getComputedStyle(document.body).backgroundColor)

  await page.emulateMedia({ colorScheme: 'dark' })
  await expect(page.locator('.snippet .snippet-dark').first()).toBeVisible()
  await expect(page.locator('.snippet .snippet-light').first()).toBeHidden()
  const dark = await page.evaluate(() => getComputedStyle(document.body).backgroundColor)

  expect(light).not.toBe(dark)
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a page component updates without replacing the document', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/page-demo')
  await expect(page).toHaveTitle(/A page component/)

  await page.locator('[data-click]').click()
  await expect(page.locator('[data-clicks]')).toHaveText('1')
  await page.locator('[data-click]').click()
  await expect(page.locator('[data-clicks]')).toHaveText('2')

  // A document morphed onto <html> would leave the body empty; the page must still exist.
  await expect(page.locator('h1')).toHaveText('A page component')
  await expect(page.locator('header')).toBeVisible()
  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the lab is the home page, and the demo pages it replaced are gone', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/')
  await expect(page.locator('h1')).toHaveText('Feature lab')
  await expect(page.locator('[data-point]')).toHaveCount(15)
  await expect(page.locator('.snippet')).toHaveCount(15)
  await expect(page.locator('[data-point="07"]')).toContainText('Rendered on the second request')

  // The page itself is clean; a visit to a removed page logs the browser's own 404, so record the
  // lab's errors first.
  expect(errors, 'the page logs no console errors').toEqual([])

  // The three framework pages the lab replaced answer 404 now.
  for (const gone of ['/posts', '/posts/1']) {
    const response = await page.goto(gone)
    expect(response?.status(), `${gone} is gone`).toBe(404)
  }
})

test('a modelable child keeps working through its own rerender', async ({ page }) => {
  const errors = await watchConsole(page)
  const failed: number[] = []
  page.on('response', (response) => {
    if (response.request().method() === 'POST' && !response.ok()) failed.push(response.status())
  })

  await page.goto('/livewire/modelable')
  await expect(page.locator('[data-parent-name]')).toHaveText('Ada')

  await page.locator('[data-child-input]').fill('Sergio')
  await expect(page.locator('[data-child-value]')).toHaveText('Sergio')
  await expect(page.locator('[data-parent-input]')).toHaveValue('Sergio')

  // The other direction: a live parent input commits the parent, and the child takes its value on
  // the next server render.
  await page.locator('[data-parent-input]').fill('Grace')
  await expect(page.locator('[data-child-value]')).toHaveText('Grace')

  // The rerender re-emits the binding attributes: a wrong `x-modelable` makes the client call a
  // method the child does not have, and the failed request shows here.
  await expect.poll(() => failed.length).toBe(0)

  await page.locator('[data-rename]').click()
  await expect(page.locator('[data-parent-name]')).toHaveText('from the server')

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a component script runs and its stylesheet is scoped to its element', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/counter')
  const root = page.locator('[wire\\:name="counter"]')
  const count = root.locator('[data-count]')

  await expect(root).toHaveAttribute('data-counter-module', 'loaded')
  await expect
    .poll(() => count.evaluate((el) => getComputedStyle(el).fontVariantNumeric))
    .toBe('tabular-nums')

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('a child mounted by an update is announced before its module runs', async ({ page }) => {
  const errors = await watchConsole(page)
  const updates: string[] = []
  page.on('response', async (response) => {
    if (response.request().method() === 'POST') {
      updates.push(await response.text().catch(() => ''))
    }
  })

  await page.goto('/livewire/lab')
  const card = page.locator('[data-lab-effects]')

  // The child already on the page ran its blocks once through the new effects.
  await expect.poll(() => windowNumber(page, '__nestedScripts')).toBe(1)
  await expect.poll(() => windowNumber(page, '__nestedAssets')).toBe(1)

  await card.locator('[data-effects-show-child]').click()
  const child = card.locator('[data-child]')
  await expect(child).toHaveCount(1)
  await expect(child).toHaveAttribute('data-child-module', 'loaded')
  await expect.poll(() => windowNumber(page, '__nestedScripts')).toBe(2)
  // Assets are page-wide: the key already ran on the first child, so it is not injected again.
  await expect.poll(() => windowNumber(page, '__nestedAssets')).toBe(1)

  expect(
    updates.some((body) => body.includes('"childScriptModules"') && body.includes('"name":"nested-child"')),
    'the update names the mounted child module',
  ).toBe(true)

  expect(errors, 'the page logs no console errors').toEqual([])
})
