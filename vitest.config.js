import { defineConfig } from 'vitest/config'
import path from 'path'

export default defineConfig({
  test: {
    environment: 'jsdom',
    globals: true,
    // The Playwright specs run in a real browser against the demo app, not in jsdom.
    exclude: ['**/node_modules/**', 'tests/browser/**'],
  },
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './js'),
    },
  },
})