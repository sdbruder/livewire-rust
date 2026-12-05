import { defineConfig } from '@playwright/test'

// The browser suite runs against the repository's fixture application on an isolated database, so
// CI and a local run never touch a development database. `scripts/e2e-db.sh` prepares it.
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
    command: `cd tests/fixtures/app && SERVER_HOST=127.0.0.1 SERVER_PORT=${port} DATABASE_URL='${database}' CACHE_STORE=memory SESSION_DRIVER=cookie APP_ENV=local APP_DEBUG=true APP_URL=http://127.0.0.1:${port} APP_KEY='base64:HPSMrEiUpE2MRDa347tQgThzlb8ncoQkmab+9mmDtIM=' cargo run --quiet`,
    url: `http://127.0.0.1:${port}/up`,
    reuseExistingServer: false,
    timeout: 240_000,
  },
})
