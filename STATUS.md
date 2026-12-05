# livewire-rust: implementation status

A Rust port of Livewire 4.x's server for Laravel for Rust, from the pinned upstream commit
`e8ffabecdfa9795f89f1ba8791161bcab6dab6c6`. The browser runtime is upstream's, unmodified.

This file records what is built, what is verified, and what is still missing. It is deliberately
specific: every claim below has a test or a command behind it.

A proof path written `tests/…` names the demo application's suite (`../laravel-rust/tests/…`),
where the HTTP-level proofs live. The crate's own integration tests are
`tests/{protocol,models,forms,validation,async_actions,macro_contract}.rs` and `tests/ui`.

## What works end to end

A page renders `<div wire:id=… wire:name=… wire:key=… wire:snapshot=… wire:effects=…>` from a
`.livewire` template, the browser runtime posts that snapshot back to the application-specific
endpoint, the server verifies it, rebuilds the typed component, runs properties and actions, and
answers with a fresh signed snapshot plus new markup. `/livewire/counter` in
`../laravel-rust` proves it, and `../laravel-rust/tests/livewire.rs` exercises every path in-process.

| Area | State | Proof |
| --- | --- | --- |
| Workspace, pinned framework (`=0.2.0`), macros crate | done | `cargo build --workspace` |
| Vendored runtime, deterministic `dist`, Vitest | done | `npm run test:run` 115 pass; two builds byte-identical |
| Wire payload contract (`_token`, three component fields, JSON, `X-Livewire`) | done | `js/request/request.spec.js` |
| Config section with upstream defaults | done | `cargo test --lib config` |
| Registry: names, duplicates, normalization, synth keys | done | `cargo test --lib registry` |
| Provider: registry freeze, engine, routes, asset injection | done | `tests/livewire.rs` |
| Request-local state instead of statics | done | `cargo test --lib context` |
| Snapshot envelope, minified order, `{}` children | done | `cargo test --lib snapshot` |
| HMAC-SHA256 checksum over `{data, memo}` without `children` | done | `cargo test --lib checksum` |
| Release token `a-{app}-{component}` | done | `tests/livewire.rs` |
| Checksum failure allowance (10 per 10 min, once per batch) | done | `src/checksum.rs` |
| `#[derive(LivewireComponent)]`: order, skip, locked, session, url, validate, synth | done | `cargo test --lib component` |
| `#[livewire::component]`: lifecycle forwarding, action dispatch, listeners, flags | done | `cargo test --lib component` |
| Dotted updates, removals, missing objects, depth guard, locked rejection | done | `cargo test --lib render` |
| `.livewire` engine over MiniJinja with the framework's helpers | done | `tests/livewire.rs` |
| Directive compilation, morph markers, derived wire keys | done | `cargo test --lib compile` |
| Root-tag injection without reformatting, escaping, root counting | done | `cargo test --lib html` |
| Frontend assets: paths, cache busting, CSP bundle, script config | done | `cargo test --lib assets`, `--lib frontend` |
| Asset endpoint serving (`js`, `min.js`, CSP, source maps) | done | `tests/livewire.rs` |
| Update guards: headers, size, component count, call count, malformed envelopes | done | `tests/livewire.rs` |
| 404 / 419 / 429 / 500 split, production leaks nothing | done | `tests/livewire.rs` |
| `wire:model` updates and typed action parameters | done | `tests/livewire.rs` |
| Effects: `html`, `dispatches`, `xjs`, `redirect`, `skipRender` | done | `tests/livewire.rs` |
| Nested components: mount, record on parent, stub on re-render | done | `src/render.rs` |
| Macro compile contract: accepted and rejected forms | done | `tests/macro_contract.rs` with 8 `tests/ui` cases |
| `url(as, use, always_show, except)` accepts Rust keywords | done | `tests/ui/pass_component.rs` |
| Auto-injection that never doubles an explicit helper | done | `tests/livewire.rs` (runtime appears once) |
| Session-backed properties: render, persist, stay out of the snapshot | done | `tests/livewire.rs` |
| Query-string properties: read on mount, described to the client | done | `tests/livewire.rs` (`as`, `use`, `alwaysShow`, `except`) |
| Downloads: `download` effect with base64 content and no render | done | `tests/livewire.rs` |
| Computed properties: template-visible, memoized per request, not dispatchable | done | `cargo test --lib component`, `tests/livewire.rs` |
| Server events: `__dispatch` resolves a declared listener, then the action allowlist | done | `tests/livewire.rs` |
| JSON actions: `memo.json`, aligned `returns`, `returnsMeta` with a status | done | `tests/livewire.rs` |
| `memo.async`, `memo.isolate`, and the `transition` effect | done | `tests/livewire.rs` |
| `make:livewire` (and `livewire:make`): module, inline view, optional js/css/test, `--force` | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:config` prints the resolved section | done | `tests/commands.rs` |
| `livewire:layout` writes a page layout that loads the runtime | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:convert` moves a component between single-file and module-and-view | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:publish` copies the embedded runtime into `public/vendor/livewire` | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:stubs` publishes the templates `make:livewire` then copies | done | `cargo test --lib commands`, `tests/commands.rs` |
| Component modules: `/js/{file}`, `/css/{file}` and `.global.css` routes; `scriptModule`, `childScriptModules`, `styleModule`, `globalStyleModule`; scoped CSS | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/browser/lab.spec.ts` |
| `@script`/`@assets` run once per component type on the initial page and land in `memo.scripts`/`memo.assets` as keys | partial | `tests/livewire.rs` (memo shape); the effects are the first gap below |
| Protocol fixtures: the envelope, effects, and memo shapes, each citing its pinned PHP source | done | `tests/protocol.rs` in both crates |
| Hydration: dotted paths, session fields, and `#[livewire(form)]` objects updated by path | done | `tests/forms.rs`, `tests/livewire.rs` |
| `testing::Testable`: mount, set, call, and assert without HTTP, with marker-aware text assertions | done | `src/testing.rs`, `tests/testing.rs` |
| Lifecycle hooks: `registry.hook(..)` sees before/after mount, update, and call | done | `src/hooks.rs`, `tests/testing.rs` |
| Authorization: a policy refuses an action, which answers `403` | done | `tests/livewire.rs` |
| Validation errors reach the browser through `memo.errors`; `error(field)` sees them on the same render; a JSON action answers `returnsMeta[index].errors` | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/validation.rs` |
| Validation rules: presence, text, numbers, choice, formats, and files (the table in `docs/reference.html`) | done | `tests/validation.rs` |
| Upload settings: `disk` is validated at boot (local only), and `cleanup = false` skips the per-upload trim | done | `cargo test --lib disk_tests`, `cargo test --lib sweep_tests` |
| Lazy and deferred components render a placeholder with `wire:init="__lazyLoad"`, then their view | done | `tests/livewire.rs` |
| Island actions answer with `effects.islandFragments` instead of `effects.html`, in the action's mode | done | `tests/livewire.rs`, `cargo test --lib render` |
| Page components: `page::render_page` mounts a component whose view extends the layout, and it stays live | done | `tests/livewire.rs` |
| `@script`/`@assets` block preprocessing: numbering, both counters apart, and ordinary Jinja untouched | done | `cargo test --lib engine` |
| Reactive props: a child takes its parent's value, and an unchanged child answers `{skip:true}` | done | `tests/livewire.rs` |
| Modelable bindings: `wire:model` on a child records `memo.bindings`/`bindingsDirectives`, injects `x-model`/`x-modelable`, seeds on mount, and honours a parent value committed in the same batch | done | `tests/lab.rs` |
| An update keeps the children its snapshot recorded, so a parent's render stubs them instead of remounting | done | `tests/livewire.rs` |
| A slot renders as safe markup, out of the snapshot's `data`, and survives the child's later renders; a tag with no content still defines an empty default slot | done | `tests/livewire.rs`, `tests/lab.rs`, `cargo test --lib render` |
| A slot is a fragment of its child, and a parent that stubs the child sends `effects.slotFragments` | done | `tests/livewire.rs`, `cargo test --lib render` |
| `#[livewire(validate(..))]` rules run against the component, and a failure renders with `memo.errors` | done | `tests/validation.rs`, `tests/livewire.rs` |
| An `async fn` action is awaited, so its body runs rather than being dropped | done | `tests/async_actions.rs` |
| Pagination: a component pages with the framework's `paginate`, and a page past the end clamps | done | `tests/livewire.rs` |
| Model synths: `#[livewire(model)]` sends a reference, fetches the row before render, and 404s a missing row; `Option<ModelRef<T>>` crosses as `null` or a key, and `Vec<ModelRef<T>>` as its keys | done | `tests/models.rs`, `tests/lab.rs`, `tests/livewire.rs` |
| A `wire:model` form string reads into a typed field, so `"4"` reaches an `i32` | done | `cargo test --lib coerce`, `tests/browser` |
| An update's markup carries `wire:id`, `wire:snapshot`, and `wire:effects`, so the client keeps the component | done | `tests/browser` |
| The client's `__lazyLoad` and `__lazyLoadIsland` reach the dispatcher | done | `tests/browser` |
| A debug error page no longer ships a stale `content-length` | done | `cargo test --lib the_debug_page_lets_hyper_set_the_length` |
| Local uploads: a signed URL, a stored file, and the field holding it | done | `tests/livewire.rs`, `tests/browser` |
| A preview is served only for an extension the configuration allows | done | `tests/livewire.rs` |
| A streamed answer sends its frames before the payload, with the stream headers | done | `tests/livewire.rs`, `tests/browser` |
| An update's snapshot carries the page's path, method, and origin — whatever method rendered the page — and another origin is refused | done | `tests/livewire.rs` |
| A `PersistentMiddleware` guard runs on every update of the page it names | done | `tests/livewire.rs` |
| Expired temporary uploads are pruned, and a fresh one survives | done | `src/uploads.rs` (unit) |
| `livewire:configure-s3-upload-cleanup` answers the upstream non-S3 error | done | demo app, `cargo run -- livewire:configure-s3-upload-cleanup` |
| Lifecycle hooks run in registration order and report what each event knows | done | `cargo test --lib hooks` |
| `page::render_page` names the component it could not find | done | `cargo test --lib page` |
| Twenty interleaved sessions keep their own state | done | `tests/concurrency.rs` |

## Deviations from upstream

- **A page component renders a fragment.** `page::render_page` returns the component's markup, and
  the route wraps it in the layout (`view("layouts.app", {"title", "content"})`). The component's
  root is an element, not `<html>`, so an update morphs the fragment the way upstream's layout
  wrapping does; a document morphed onto `<html>` would remove head and body.
- **`wire:navigate` is the client's.** The links swap the body of a plain GET response; the server
  answers an ordinary page, as upstream does. There is no separate navigation endpoint to port.
- **A persistent guard is a Rust trait**, `PersistentMiddleware::handle(request, page)`, registered
  with `registry.persistent(..)`. Upstream keys middleware by route and replays the framework's
  pipeline; this port runs the registered guards, in order, with the update's request and the
  page's recorded context.
- **Forwarded HTML attributes are recorded, not merged.** An attribute on a `<livewire:…>` tag that
  is not a mount prop lands in the request metadata; it is not written onto the child's root
  element. Write the attribute in the child's own markup.
- **Only the wire forms that need a tag carry one.** The synthesizers are `arr`, `std`, `str`,
  `int`, `float`, and `mdl`; form objects, uploaded files, and paginators cross as plain JSON and
  strings, with the Rust field type as the allowlist. There are no `form`, `fil`, `wrbl`, or
  paginator synth keys.

## Not implemented yet

Ordered by relevance: a feature people hit first comes first, tooling last. These are gaps, not
placeholders; nothing below is faked or stubbed. Proof paths written `tests/…` are the demo
application's suite in `../laravel-rust/tests/…`.

1. **Script and asset effects.** An `@script` or `@assets` block renders inline where it appears and
   is recorded in `memo.scripts`/`memo.assets` as a key. No `effects.scripts` object and no
   response-level `assets` object are sent, so a component mounted during an update, or by a lazy
   load, inserts its block into the DOM without executing it. Upstream captures the block and lets
   the client run or inject it after the morph.
2. **Upload storage breadth.** S3 is absent: no presigned uploads and no bucket-lifecycle branch.
   Of the configured upload rules, only `max:<kilobytes>` is read.
3. **`component_layout` and the `layout`/`title` options.** Accepted and inert: a page component
   extends its layout in its own view instead of declaring one.
4. **Computed property options.** `#[livewire(computed)]` memoizes per request, but
   `computed(cache = …, persist = …, seconds = …, key = …, tags = …)` is refused at compile time.
5. **Authorization gates.** A policy is a per-action function (`#[livewire(authorize(path))]`);
   there is no gate or policy object registered once and reused across actions.
6. **The form generator.** Form objects themselves work (`tests/forms.rs`); `livewire:form` would
   write the struct an `#[livewire(form)]` field expects. There is no `livewire:attribute` analogue
   because behaviour is a macro, which the site's by-design section states.
7. **Placeholder slots for a lazy child.** A lazy child's slot content is evaluated on the first
   request and stored in its snapshot; the placeholder shows none of it, and it appears with the
   loaded view. Upstream defers the evaluation and renders the slot on the placeholder.
8. **`WithPagination` as a trait.** Actions are inherent methods the macro publishes, so a trait
   cannot add `nextPage`/`previousPage`; each component declares its one-line wrappers.
9. **A PHP oracle run.** The fixtures are shapes read out of the pinned sources, cited per field;
    no PHP application was executed.
10. **The browser suite is not in CI.** Two spec files with nineteen tests drive Chromium against an
    isolated SQLite database and pass; CI runs only the server-side gates.


## Running it

```sh
# the crate
cd livewire-rust
cargo test --workspace --all-features
cargo clippy --workspace --all-targets
npm ci && npm run test:run && npm run build

# the application
cd ../laravel-rust
cargo test --all-targets
cargo run            # then open http://127.0.0.1:8000/livewire/counter

# the documentation site (static, no build step)
cd livewire-rust
php -S 127.0.0.1:8117 -t docs
```

## Design decisions worth knowing

- **No statics.** Upstream's render stack, component stack, and weak maps became one
  `LivewireRequest` in the framework's request-local store, so two applications in one test process
  cannot see each other's state.
- **Typed components, not reflection.** The derive writes an ordered field table; the server never
  inspects a type at runtime and never instantiates a type named by input.
- **The endpoint prefix comes from the configured `APP_KEY` string**, because the page and the
  registered route must hash the same bytes.
- **Debug mode renders the framework's page for the three errors upstream does** (corrupt payload,
  release mismatch, unknown method); production answers the bare status.
- **`missing_errors_doc` is allowed** in this crate: every fallible function returns
  `LivewireError`, whose variants each document one failure.
