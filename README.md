# Livewire for Rust

[![CI](https://github.com/sdbruder/livewire-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/sdbruder/livewire-rust/actions/workflows/ci.yml)
[![Docs](https://img.shields.io/badge/docs-livewirerust.com-fb70a9)](https://livewirerust.com/)

Server-rendered reactive components for [Laravel for Rust](https://laravel.com/rust). This crate is
the server half of a port of [Livewire](https://livewire.laravel.com) 4.x, audited against v4.4.13
with the pinned PHP source commit `e8ffabe` (the v4.4.11 source); the browser runtime under `js/`
and `dist/` is Livewire's own, synced to v4.4.13 (`d51410ae`), and reused unchanged.

The documentation site is at <https://livewirerust.com/>, and its source is `docs/`. A deployed example plays
through every capability at <https://livewire-rust-example.bruder.com.br/>. What is tested is in `STATUS.md`; the
release notes are in `CHANGELOG.md`; the site's overview states what is included, what remains, and what differs
from PHP by design.

## Install

```sh
cargo add livewire-rust
# with model references and pagination, plus one database driver:
cargo add livewire-rust --features database-sqlite
```

The crate is `livewire-rust`; the library it provides is `livewire`, so the first line of a file
that uses it is `use livewire::…`. The manifest pins the framework to an exact version; `Cargo.toml` is authoritative.

```rust
use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i32,
    #[livewire(locked)]
    pub id: String,
}

#[component]
impl Counter {
    pub fn mount(&mut self, count: Option<i32>) {
        self.count = count.unwrap_or(0);
        self.id = laravel::str::random(20);
    }

    pub fn increment(&mut self) {
        self.count += 1;
    }
}
```

Register the components once, in the provider:

```rust
use livewire::LivewireServiceProvider;

laravel::Application::configure().with_providers(|providers| {
    providers.add(LivewireServiceProvider::new(|components: &mut livewire::ComponentRegistry| {
        components.register::<Counter>("counter").expect("unique");
    }));
});
```

A page then renders it with `{{ livewire("counter", {"count": 5}) }}`, and the response carries the
styles and scripts. The runtime posts each interaction back to `/livewire-<hash>/update`, where the
server verifies the signed snapshot, runs the component, and answers with new markup and effects.

`../livewire-rust-live` is a working application with a `counter` component on `/livewire/counter`;
`tests/livewire.rs` there exercises every protocol path.

## Features

`database` adds model synths, paginators, and persistent middleware, and needs a driver beside it:
`database-sqlite`, `database-mysql`, or `database-postgres`. The framework's `database` feature
alone leaves its connection enum empty, so enabling it without one cannot compile.

`s3` stores temporary uploads on an S3-compatible disk, redirects previews to a bucket temporary
URL, and enables `livewire:configure-s3-upload-cleanup` to write the one-day lifecycle rule.

## What works, and what does not

[`STATUS.md`](STATUS.md) lists each area with the test or command that proves it. No tracked gap
remains; what differs from upstream is by design. The deployed lab demonstrates the closed gaps:
computed cache tags, configured component locations and namespaces, counting-emoji directory forms,
and island placeholders inside conditionals with `memo.islands`.

## Development

```sh
scripts/check.sh        # format, features, clippy, docs, tests, and the runtime suite
cargo test --workspace --all-features
npm ci && npm run build # rebuilds dist/, byte-identically
```

## Maintenance

The recurring remote work has scripts, so it is not retyped each time:

- `scripts/watch.sh status` — versions, latest CI/Pages/publish runs, crates.io, live status codes.
- `scripts/watch.sh ci|pages|publish|crates` — wait for one of them and fail on a bad conclusion.
- `scripts/site.sh "message"` — check docs links, commit `docs/`, wait for Pages, probe the live site.
- `scripts/release.sh X.Y.Z` — grouped release: bump, gate, tag, publish, verify, then redeploy
  the example lab (`--no-example` skips it; dry-run supported).
- `scripts/deploy-example.sh` — cross-build and deploy the lab. The lab runs as the `livewire`
  Coolify Service on `cax21.bruder.com.br`; the script delegates to
  `../cax21/scripts/update-livewire.sh`, which packages the binary, `resources/` and
  `database/`, builds the image and deploys it. `--check` reports what would ship.

`AGENTS.md` records the conventions these gates enforce, and `.github/workflows/ci.yml` runs the same
checks for every push.

`dist/` is committed, so an application that depends on this crate never runs Node.

## License

MIT, as [`LICENSE.md`](LICENSE.md) records. The vendored runtime and the protocol it speaks are
Livewire's, copyright Caleb Porzio, under the same license.
