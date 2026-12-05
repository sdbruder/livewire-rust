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
| `livewire:form` writes a form struct under `component_path/forms`, filling a published stub when present | done | `tests/commands.rs` |
| `livewire:layout` writes a page layout that loads the runtime | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:convert` moves a component between single-file and module-and-view | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:publish` copies the embedded runtime into `public/vendor/livewire` | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:stubs` publishes the templates `make:livewire` then copies | done | `cargo test --lib commands`, `tests/commands.rs` |
| Component modules: `/js/{file}`, `/css/{file}` and `.global.css` routes; `scriptModule`, `childScriptModules`, `styleModule`, `globalStyleModule`; scoped CSS | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/browser/lab.spec.ts` |
| `@script` blocks are captured into `effects.scripts` per component instance; `@assets` into the response `assets` object once per page, skipped when the memo already carries the key; lazy loads run both | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/browser/lab.spec.ts`, `tests/browser/livewire.spec.ts` |
| Protocol fixtures: the envelope, effects, and memo shapes, each citing its pinned PHP source | done | `tests/protocol.rs` in both crates |
| Hydration: dotted paths, session fields, and `#[livewire(form)]` objects updated by path | done | `tests/forms.rs`, `tests/livewire.rs` |
| `testing::Testable`: mount, set, call, and assert without HTTP, with marker-aware text assertions | done | `src/testing.rs`, `tests/testing.rs` |
| Lifecycle hooks: `registry.hook(..)` sees before/after mount, update, and call | done | `src/hooks.rs`, `tests/testing.rs` |
| Authorization: a per-action policy or a gate registered once on the registry refuses an action, which answers `403` | done | `tests/livewire.rs` |
| Browser suite: two Playwright specs run against the repository fixture application in CI | done | `npx playwright test`, `.github/workflows/ci.yml` |
| Upload rules: `required`, `file`, `image`, `mimes`, `mimetypes`, `max`, `min`, `between` are enforced before the write | done | `cargo test --lib the_file_rules_are_interpreted` |
| Validation errors reach the browser through `memo.errors`; `error(field)` sees them on the same render; a JSON action answers `returnsMeta[index].errors` | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/validation.rs` |
| Validation rules: presence, text, numbers, choice, formats, and files (the table in `docs/reference.html`) | done | `tests/validation.rs` |
| Upload settings: any configured disk is accepted, an unknown name stops boot, and `cleanup = false` skips the per-upload trim | done | `cargo test --lib disk_tests`, `cargo test --lib sweep_tests` |
| Lazy and deferred components render a placeholder with `wire:init="__lazyLoad"`, then their view | done | `tests/livewire.rs` |
| Island actions answer with `effects.islandFragments` instead of `effects.html`, in the action's mode | done | `tests/livewire.rs`, `cargo test --lib render` |
| Page components: `page::render_page` mounts the fragment and wraps it in the class `layout` or `component_layout`, passing `title` | done | `tests/livewire.rs` |
| `@script`/`@assets` block preprocessing: numbering, both counters apart, and ordinary Jinja untouched | done | `cargo test --lib engine` |
| Reactive props: a child takes its parent's value, and an unchanged child answers `{skip:true}` | done | `tests/livewire.rs` |
| Modelable bindings: `wire:model` on a child records `memo.bindings`/`bindingsDirectives`, injects `x-model`/`x-modelable`, seeds on mount, and honours a parent value committed in the same batch | done | `tests/lab.rs` |
| An update keeps the children its snapshot recorded, so a parent's render stubs them instead of remounting | done | `tests/livewire.rs` |
| A slot renders as safe markup, out of the snapshot's `data`, and survives the child's later renders; a tag with no content still defines an empty default slot | done | `tests/livewire.rs`, `tests/lab.rs`, `cargo test --lib render` |
| A slot is a fragment of its child, and a parent that stubs the child sends `effects.slotFragments` | done | `tests/livewire.rs`, `cargo test --lib render` |
| `#[livewire(validate(..))]` rules run against the component, and a failure renders with `memo.errors` | done | `tests/validation.rs`, `tests/livewire.rs` |
| An `async fn` action is awaited, so its body runs rather than being dropped | done | `tests/async_actions.rs` |
| Pagination: a component pages with the framework's `paginate`, and a page past the end clamps; `#[component(paginate)]` plus `WithPagination` publishes the four page actions | done | `tests/livewire.rs` |
| Model synths: `#[livewire(model)]` sends a reference, fetches the row before render, and 404s a missing row; `Option<ModelRef<T>>` crosses as `null` or a key, and `Vec<ModelRef<T>>` as its keys | done | `tests/models.rs`, `tests/lab.rs`, `tests/livewire.rs` |
| A `wire:model` form string reads into a typed field, so `"4"` reaches an `i32` | done | `cargo test --lib coerce`, `tests/browser` |
| An update's markup carries `wire:id`, `wire:snapshot`, and `wire:effects`, so the client keeps the component | done | `tests/browser` |
| The client's `__lazyLoad` and `__lazyLoadIsland` reach the dispatcher | done | `tests/browser` |
| A debug error page no longer ships a stale `content-length` | done | `cargo test --lib the_debug_page_lets_hyper_set_the_length` |
| Local uploads: a signed upload URL, a signed temporary reference, and the field holding the bare name | done | `tests/livewire.rs`, `tests/browser` |
| A forged temporary reference is refused with `403`; `_uploadErrored` records its message in `memo.errors` | done | `tests/livewire.rs` |
| A preview URL is signed and served only for an extension the configuration allows | done | `tests/livewire.rs` |
| A streamed answer sends its frames before the payload, with the stream headers | done | `tests/livewire.rs`, `tests/browser` |
| An update's snapshot carries the page's path, method, and origin — whatever method rendered the page — and another origin is refused | done | `tests/livewire.rs` |
| A `PersistentMiddleware` guard runs on every update of the page it names | done | `tests/livewire.rs` |
| Expired temporary uploads are pruned, and a fresh one survives | done | `src/uploads.rs` (unit) |
| S3/disk storage: writes, deletes, previews, and scheduled pruning go through the configured `filesystems` disk; S3 uploads are server-proxied | done | `cargo test --test livewire upload`, `cargo test --lib s3` |
| `livewire:configure-s3-upload-cleanup` adds a one-day bucket lifecycle for the temporary prefix | done | `cargo check --all-features`, `cargo test --lib s3` |
| Lifecycle hooks run in registration order and report what each event knows | done | `cargo test --lib hooks` |
| `page::render_page` names the component it could not find | done | `cargo test --lib page` |
| Twenty interleaved sessions keep their own state | done | `tests/concurrency.rs` |

## Deviations from upstream

- **A page component's document is composed by the crate.** `page::render_page` mounts the
  fragment and wraps it in the class `layout` (or `component_layout`), then the route answers with
  that document. The component's root stays an element, not `<html>`, so an update morphs the
  fragment and never the document.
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
- **Locale and back-button cache are not ported.** Upstream stores `memo.locale` and restores the
  application locale on every request, and `disableBackButtonCache()` adds no-store headers. This
  framework exposes no locale setter and no response-header hook in the component lifecycle, so
  neither has a server counterpart here.

## Not implemented yet

Ordered by return over effort: the first item buys the most parity for the least work. Each is a
gap, not a placeholder; nothing below is faked or stubbed.

1. **Forwarded HTML attributes.** (return medium / effort low) A plain attribute on a child tag is
   recorded in the request metadata and split off, but never merged into the child's root element.
   Upstream writes the unmatched attributes onto that element.
2. **Computed property options.** (return medium / effort high) `#[livewire(computed)]` memoizes per
   request, but `computed(cache = …, persist = …, seconds = …, key = …, tags = …)` is refused at
   compile time. Rendering is synchronous while the framework cache is async, so this needs an
   async render phase rather than a local patch.
3. **Direct S3 uploads.** (return medium / effort high) Upstream answers with
   `upload:generatedSignedUrlForS3`, and the browser PUTs to a presigned bucket URL; it also refuses
   multiple files. This port writes every upload through its own multipart endpoint, so the bytes
   cross the application and that path is unused.
4. **Full-page `lazy`/`defer`.** (return medium / effort high) Embedded components lazy-load through
   the placeholder; a page component renders its document on the first request. Upstream defers the
   page body too.
5. **Batched model references.** (return medium / effort medium) A `Vec<ModelRef<T>>` fetches one
   row per reference instead of one query for the set. The values are correct; the query count is
   not.
6. **Streaming is buffered, and only the directive form is sent.** (return low / effort medium) The
   handler collects frames and the final payload and sends them in one body, with no
   `X-Accel-Buffering: no`. A frame carries `id`, `type`, `content`, and `mode`; upstream's `el` and
   `ref` targets are not written, so `wire:stream` works but an element or ref target does not.
7. **Synth parity.** (return low / effort medium) There are no `form`, `fil`, `wrbl`, `enm`, or
   paginator synth keys; those values cross as plain JSON, strings, or arrays. A custom wireable
   class interface does not exist.
8. **Locale persistence.** (return low / effort medium) Upstream writes `memo.locale` and restores
   it on every request. The Rust framework exposes no locale setter, so a component has no locale
   memo.
9. **Back-button cache disabling.** (return low / effort low) Upstream's
   `disableBackButtonCache()` adds no-store response headers; this port has no equivalent lifecycle
   hook or response-header surface.
10. **Unknown upload rules.** (return low / effort medium) `dimensions` and other Laravel file rules
    are recorded but not interpreted; only `required`, `file`, `image`, `mimes`, `mimetypes`,
    `max`, `min`, and `between` are enforced.
11. **A custom placeholder view cannot print `{{ slot }}`.** (return low / effort low) The configured
    placeholder is rendered as the component's own markup; a slot is not extracted into it.
12. **No model collection, lazy proxy, or bare model field.** (return low / effort high)
    `ModelRef<T>` is the only model field form; `Post` itself is refused at compile time.
13. **Legacy model binding is not implemented.** (return low / effort medium) The
    `legacy_model_binding` configuration field is read and exposed but nothing consumes it; a direct
    model field is refused at compile time regardless of its value.
14. **A PHP oracle run.** (return low / effort high) The fixtures are shapes read out of the pinned
    sources, cited per field; no PHP application was executed.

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
