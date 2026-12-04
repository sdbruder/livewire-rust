# Livewire for Rust

Server-rendered reactive components for [Laravel for Rust](https://laravel.com/rust). This crate is
the server half of a port of [Livewire](https://livewire.laravel.com) 4.x, pinned to the upstream
commit `e8ffabe`; the browser runtime under `js/` and `dist/` is Livewire's own and is reused
unchanged.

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

`../laravel-rust` is a working application with a `counter` component on `/livewire/counter`;
`tests/livewire.rs` there exercises every protocol path.

## What works, and what does not

[`STATUS.md`](STATUS.md) lists each area with the test or command that proves it, and each gap
without one. In short: rendering, snapshots, checksums, actions, property updates, events, redirects,
asset serving, and nested components work; validation, authorization policies, computed properties,
lazy loading, islands, uploads, streaming, page components, and the console commands do not yet.

## Development

```sh
cargo test --workspace --all-features   # 158 tests
cargo clippy --workspace --all-targets  # no warnings
npm ci && npm run test:run              # the vendored runtime's own suite
npm run build                           # rebuilds dist/, byte-identically
```

`dist/` is committed, so an application that depends on this crate never runs Node.

## License

MIT, as [`LICENSE.md`](LICENSE.md) records. The vendored runtime and the protocol it speaks are
Livewire's, copyright Caleb Porzio, under the same license.
