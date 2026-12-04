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

test('the island ticks in place, and the scripts ran once for the whole page', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/livewire/lab')

  const ticker = page.locator('[data-point="08"]')
  await expect(ticker.locator('[data-count]')).toHaveText('0')
  await page.locator('[data-tick]').click()
  await expect(ticker.locator('[data-count]')).toHaveText('1')

  expect(await windowNumber(page, '__counterScripts')).toBe(1)
  expect(await windowNumber(page, '__labAssets')).toBe(1)

  expect(errors, 'the page logs no console errors').toEqual([])
})

test('the lazy section fills itself in, and the nav reaches the lab', async ({ page }) => {
  const errors = await watchConsole(page)

  await page.goto('/')
  await page.locator('[data-nav-lab]').click()

  // The counter's `always_show` query field appends itself to the page's URL.
  await expect(page).toHaveURL(/\/livewire\/lab(\?.*)?$/)
  await expect(page.locator('[data-point="07"]')).toContainText('Rendered on the second request')
  expect(errors, 'the page logs no console errors').toEqual([])
})
