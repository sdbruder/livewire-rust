# Livewire for Rust

This is a library crate (lib name `livewire`) and its proc-macro crate, consumed by a Laravel for Rust application by path. It ports the server half of Livewire 4.x to Laravel for Rust and reuses Livewire's own browser runtime unchanged, so the wire contract is not ours to redesign.

## Project Layout

- `src/component.rs` — `Component`, `LivewireState`, `ComponentContext`, `Params`, `Call`, `WireField`.
- `src/render.rs` — mount, update, snapshots, query binding, returns, reactive `skip`, slot and island fragments.
- `src/handlers/mod.rs` — the update endpoint: guards, limits, the per-component pipeline.
- `src/engine.rs` — the `.livewire` template engine, the page-facing `livewire*()` functions, block preprocessing.
- `src/compile.rs` — directives to Jinja, morph markers, derived wire keys.
- `src/context.rs` — `LivewireRequest`, the request-local replacement for upstream statics.
- `src/frontend.rs`, `src/routes.rs` — endpoint paths, name encoding, asset and module routes.
- `src/commands.rs` — `livewire:*` commands and their planners.
- `src/error.rs` — every failure, with the status upstream answers.
- `src/testing.rs` — the in-process `Testable` harness.
- `macros/src/lib.rs` — `#[derive(LivewireComponent)]`, `#[livewire::component]`, field options.
- `js/**`, `dist/**` — the vendored runtime and its deterministic build; behavior is upstream's.
- `tests/` — crate tests (`fixtures/protocol/`, `trybuild` cases, concurrency).
- `STATUS.md` — what works and what is absent, item by item.

## Commands

- Everything: `scripts/check.sh`
- Remote upkeep: `scripts/watch.sh status`; publish docs with `scripts/site.sh`; release with `scripts/release.sh`; deploy the lab with `scripts/deploy-example.sh`
- Format: `cargo fmt` (check: `cargo fmt --check`)
- Lint: `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- Test: `cargo test --workspace --all-features`
- Docs: `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features`
- Runtime suite: `npm run test:run`; build: `npm run build`

## Conventions

- Read the pinned sources before changing behavior: the PHP at `~/src/livewire-php` (commit `e8ffabe`) for the server rule, and `js/**` for what the client actually reads. Never guess a wire shape from memory or from a later Livewire version.
- Verify framework APIs against the installed `laravel-rust` crates, at the exact version pinned in `Cargo.toml`, in the cargo registry. Every framework dependency is renamed to `laravel`; without `package = "..."` a second copy collides with E0464.
- Match sibling files. Group related types where they are used: an error variant lives in `src/error.rs` with its status, a field option lives with the other options in the macro. No speculative abstraction, no repository or service layers.
- Write direct, idiomatic Rust. Short cohesive functions, shallow structure, no narration in comments — comment the non-obvious *why* only.
- The public surface is documented and `unsafe` is forbidden; both are enforced by `[lints]` in `Cargo.toml`. Every public item carries a doc comment, and an example that needs a request context is marked `no_run`.
- Generated code qualifies everything: `::livewire::__private::…` inside the crate, `<Self as ::livewire::component::LivewireState>::…` for trait calls, because the consuming file has not imported our traits.
- A behavior change lands in both repositories: the crate, then the demo application's component, view, and `tests/livewire.rs` (use `Testable` for component-level assertions). Commands and protocol shapes get their own focused tests.
- Missing behavior is recorded in `STATUS.md` in user terms; it is never stubbed, faked, or hidden behind a placeholder that pretends to work.
- Documentation lands with the change: `docs/*.html` first, then the agent Markdown with `uv run --with markdownify --with beautifulsoup4 python scripts/docs-md.py` (the `docs/*.md` set is generated, never hand-edited), and `scripts/check.sh` fails when it is stale. `STATUS.md`, the pages it names, the README, and the live-lab text are updated in the same task that alters a feature or a gap. Never leave the site describing an old behavior for a later pass.
- Releases are grouped. Do not cut a version for each task: keep the change under `CHANGELOG.md`'s `Unreleased` section and cut when the user asks or a meaningful batch is complete.
- Each release section ends with a `### Thanks` list of external contributors (GitHub name, handle, and what they did); omit it when there are none.

- **Scripted patches fail loudly.** `cargo fmt` reflows text, so a search-and-replace anchor copied from an older read can miss and the patch silently does nothing. Assert each anchor matched (`assert old in text`) before writing, or grep the result after; a no-op must fail the run, not the next test.

## Tests

- Pure logic: unit tests next to the code (`#[cfg(test)]`), e.g. snapshot round-trips, fragment cutting, directive preprocessing.
- Macros: `tests/macro_contract.rs` with `tests/ui/*.rs`; regenerate expectations with `TRYBUILD=overwrite cargo test --test macro_contract`.
- Wire shapes: `tests/fixtures/protocol/*.json`, each naming the PHP file and line it was read from.
- Isolation: `tests/concurrency.rs` runs interleaved sessions and asserts no leakage.
- Application behavior: HTTP tests with `#[laravel::test]` and real cookies, CSRF, and `X-Livewire`.
