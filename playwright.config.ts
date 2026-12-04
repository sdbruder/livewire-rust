import { defineConfig } from '@playwright/test'

// The browser suite runs against the demo application on an isolated database, so a run never
// touches the development data. `scripts/e2e-db.sh` prepares that database.
const port = 8123
const database = 'sqlite:////tmp/livewire-rust-e2e.sqlite?mode=rwc'

export default defineConfig({
  testDir: 'tests/browser',
  timeout: 30_000,
  fullyParallel: false,
  reporter: [['line']],
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
  },
  webServer: {
    command: `cd ../laravel-rust && SERVER_HOST=127.0.0.1 SERVER_PORT=${port} DATABASE_URL='${database}' CACHE_STORE=memory SESSION_DRIVER=cookie cargo run --quiet`,
    url: `http://127.0.0.1:${port}/up`,
    reuseExistingServer: false,
    timeout: 240_000,
  },
})
