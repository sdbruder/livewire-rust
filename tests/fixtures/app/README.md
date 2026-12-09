# Browser fixture application

A snapshot of the demo application's routes, components, views, models, and migrations, kept here
so `npx playwright test` and the CI browser job have a server to run. It is not the documented
example; `../livewire-rust-live` is. Update this snapshot when a browser test needs markup or behavior it
does not yet carry.

`scripts/e2e-db.sh` migrates and seeds an isolated SQLite database at
`/tmp/livewire-rust-e2e.sqlite`; Playwright starts this app on port 8123 with that database, memory
cache, and cookie sessions.
