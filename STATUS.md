# livewire-rust: implementation status

A Rust port of Livewire 4.x's server for Laravel for Rust, from the pinned upstream commit
`e8ffabecdfa9795f89f1ba8791161bcab6dab6c6`. The browser runtime is upstream's, unmodified.

This file records what is built, what is verified, and what is still missing. It is deliberately
specific: every claim below has a test or a command behind it.

## What works end to end

A page renders `<div wire:id=… wire:name=… wire:key=… wire:snapshot=… wire:effects=…>` from a
`.livewire` template, the browser runtime posts that snapshot back to the application-specific
endpoint, the server verifies it, rebuilds the typed component, runs properties and actions, and
answers with a fresh signed snapshot plus new markup. `/livewire/counter` in
`../laravel-rust` proves it, and `tests/livewire.rs` exercises every path in-process.

| Area | State | Proof |
| --- | --- | --- |
| Workspace, pinned framework (`=0.1.4`), macros crate | done | `cargo build --workspace` |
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
| Component module routes: `/js/{file}` and `/css/{file}` with encoded names | done | `cargo test --lib frontend`, `tests/livewire.rs` |
| `@script`/`@assets` run once per component type and land in `memo.scripts`/`memo.assets` | done | `tests/livewire.rs` |
| Protocol fixtures: the envelope, effects, and memo shapes, each citing its pinned PHP source | done | `tests/protocol.rs` in both crates |
| Hydration: dotted paths, session fields, and `#[livewire(form)]` objects updated by path | done | `tests/forms.rs`, `tests/livewire.rs` |
| `testing::Testable`: mount, set, call, and assert without HTTP, with marker-aware text assertions | done | `src/testing.rs`, `tests/testing.rs` |
| Lifecycle hooks: `registry.hook(..)` sees before/after mount, update, and call | done | `src/hooks.rs`, `tests/testing.rs` |
| Authorization: a policy refuses an action, which answers `403` | done | `tests/livewire.rs` |
| Validation errors reach the browser through `memo.errors` | done | `tests/testing.rs` |
| Lazy and deferred components render a placeholder with `wire:init="__lazyLoad"`, then their view | done | `tests/livewire.rs` |
| Island actions answer with `effects.islandFragments` instead of `effects.html`, in the action's mode | done | `tests/livewire.rs`, `cargo test --lib render` |
| Page components: `page::render_page` mounts a component whose view extends the layout, and it stays live | done | `tests/livewire.rs` |
| `@script`/`@assets` block preprocessing: numbering, both counters apart, and ordinary Jinja untouched | done | `cargo test --lib engine` |
| Reactive props: a child takes its parent's value, and an unchanged child answers `{skip:true}` | done | `tests/livewire.rs` |
| An update keeps the children its snapshot recorded, so a parent's render stubs them instead of remounting | done | `tests/livewire.rs` |
| A slot renders as safe markup, out of the snapshot's `data`, and survives the child's later renders | done | `tests/livewire.rs`, `cargo test --lib render` |
| A slot is a fragment of its child, and a parent that stubs the child sends `effects.slotFragments` | done | `tests/livewire.rs`, `cargo test --lib render` |
| `#[livewire(validate(..))]` rules run against the component, and a failure renders with `memo.errors` | done | `tests/validation.rs`, `tests/livewire.rs` |
| An `async fn` action is awaited, so its body runs rather than being dropped | done | `tests/async_actions.rs` |
| Pagination: a component pages with the framework's `paginate`, and a page past the end clamps | done | `tests/livewire.rs` |
| Model synths: `#[livewire(model)]` sends a reference, fetches the row before render, and 404s a missing row | done | `tests/models.rs`, `tests/livewire.rs` |
| A `wire:model` form string reads into a typed field, so `"4"` reaches an `i32` | done | `cargo test --lib coerce`, `tests/browser` |
| An update's markup carries `wire:id`, `wire:snapshot`, and `wire:effects`, so the client keeps the component | done | `tests/browser` |
| The client's `__lazyLoad` and `__lazyLoadIsland` reach the dispatcher | done | `tests/browser` |
| A debug error page no longer ships a stale `content-length` | done | `tests/browser` |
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


- **`WithPagination` is not a trait here.** Actions are inherent methods that the `#[component]`
  macro publishes, so a trait cannot add `nextPage`/`previousPage` to the browser's reach. A
  component declares `next`, `previous`, and `go` itself, each one line over the framework's
  paginator.

## Known divergences

These are accepted gaps inside features the matrix calls done. Each is visible in the source rather
than hidden:

- `#[livewire(modelable)]` is parsed, and `memo.bindings` is read by the child-render path, but
  nothing writes it: a modelable child behaves as an ordinary child.
- `temporary_file_upload.disk` and `.cleanup` are not read. The local disk is the only one, and the
  schedule from `docs/uploads.md` is the cleanup.
- A component's JavaScript and CSS module endpoints exist, but neither `scriptModule` nor
  `styleModule` is emitted in the effects, so a module is not loaded by a render.
- `component_layout` and the `layout`/`title` class options are accepted and inert: a page
  component extends its layout in its own view, as `page::render_page` documents.
- `Option<ModelRef<T>>` and `Vec<ModelRef<T>>` are refused by the macro, with the message named in
  `docs/model-synths.md`.

## Not implemented yet

These are gaps, not placeholders: nothing below is faked or stubbed, it is simply absent.

1. **Placeholder slots for a lazy child.** A child that is lazy and receives a slot renders that
   content on its placeholder render instead of upstream's placeholder slot, which brings the real
   content in with the lazy load.
2. **Persistent middleware and `wire:navigate`.** A page component's route keeps its own middleware,
   but an update does not replay it: nothing carries `memo.path`/`method`/`origin` or a registered
   persistent-middleware table, so a route guard runs on the page request only. The client's
   `wire:navigate` works as a plain GET; the server-side navigate bookkeeping is absent.
3. **Validation, the rest of it.** Four rules are generated — `required`, `string`,
   `min_length(n)`, `max_length(n)` — because this port maps the declared strings to the
   framework's rule constructors itself; any other rule is a compile error. A failure lives in
   `memo.errors` and renders, but there is no `@error` directive, no old input, and a JSON action's
   errors do not go to `returnsMeta`.
4. **Authorization gates.** A policy is a per-action function (`#[livewire(authorize(path))]`) and a
   denied action is tested (a `403`, or a `returnsMeta` status for a JSON one); there is no separate
   gate or policy object to register once.
5. **Computed property options.** `#[livewire(computed)]` works and memoizes per request, but
   `computed(cache = …, persist = …, seconds = …, key = …, tags = …)` is refused at compile time:
   caching needs the cache store and an async phase this port does not have.
6. **`wire:modelable` bindings.** A reactive prop now resets its child and an unchanged child skips
   its render, but a child still cannot *bind* its own field to a parent's: `memo.bindings` and
   `bindingsDirectives` are absent, so `#[livewire(modelable)]` is recorded and not read.
5. **Lazy, defer, islands, slots, SFC modules.** Compilation emits island fragment comments and
   lazy attributes, but the server does not render placeholders, `__lazyLoad`, `__lazyLoadIsland`,
   `slotFragments`, `islandFragments`, or per-component JS/CSS module routes.
6. **Model, collection, file, wireable, form, and paginator synthesizers.** Only
   `arr`/`std`/`str`/`int`/`float` are registered, so a component cannot hold a `Post` directly;
   fetched rows must be passed as props. Those adapters are newtypes: a field marked
   `#[livewire(synth(…))]` declares the adapter's type, not a bare `Vec`/`String`.
7. **Two generator commands.** Form objects themselves exist: a nested struct with
   `#[livewire(form)]` crosses the wire as one object and the browser updates `field.subfield`
   paths into it (`tests/forms.rs`). What is missing is the generator: `livewire:form` would write
   that struct, and `livewire:attribute` has no analogue at all, because a Rust behaviour is a
   macro, not a class an application registers.
   `livewire:configure-s3-upload-cleanup` exists and answers what upstream answers when the
   temporary disk is not S3: the exact error and a zero exit. Its S3 branch is reported as
   unsupported — the port has no S3 disk, so there is no bucket lifecycle to change — and the local
   disk it does ship is pruned by a scheduled `livewire::uploads::prune`.
8. **A PHP oracle run.** The fixtures are shapes read out of the pinned sources, cited per field;
    no PHP application was executed.
9. **A browser test, outside CI.** `playwright.config.ts` starts the demo application on an
    isolated SQLite database (`scripts/e2e-db.sh` prepares it) and six specs drive it in Chromium:
    the counter, `wire:model` typing, the lazy load, an island, a model reference, and a reactive
    child. They pass, and they found four server bugs that no HTTP test could (see the table above).
    CI still runs only the server-side gates, because a browser image and the database step are the
    host's to provide.
10. **S3 storage.** Uploads work end to end, streaming included. The local temporary directory is
    pruned daily by the schedule (`livewire::uploads::prune`, tested for both branches), and the
    cleanup command reports the upstream error for a non-S3 disk. S3 itself is absent, so the
    command's bucket-lifecycle branch answers that it is unsupported. Of the configured rules only
    `max:<kilobytes>` is read.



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
