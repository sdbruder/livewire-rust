# livewire-rust: implementation status

A Rust port of Livewire 4.x's server for Laravel for Rust, from the pinned upstream commit
`e8ffabecdfa9795f89f1ba8791161bcab6dab6c6`. The browser runtime is upstream's, unmodified.

This file records what is built, what is verified, and what is still missing. It is deliberately
specific: every claim below has a test or a command behind it.

A proof path written `tests/…` names the demo application's suite (`../livewire-rust-live/tests/…`),
where the HTTP-level proofs live. The crate's own integration tests are
`tests/{protocol,models,forms,validation,async_actions,macro_contract}.rs` and `tests/ui`.

## What works end to end

A page renders `<div wire:id=… wire:name=… wire:key=… wire:snapshot=… wire:effects=…>` from a
`.livewire` template, the browser runtime posts that snapshot back to the application-specific
endpoint, the server verifies it, rebuilds the typed component, runs properties and actions, and
answers with a fresh signed snapshot plus new markup. `/livewire/counter` in
`../livewire-rust-live` proves it, and `../livewire-rust-live/tests/livewire.rs` exercises every path in-process.

| Area | State | Proof |
| --- | --- | --- |
| Workspace, pinned framework (`=0.3.0`), macros crate | done | `cargo build --workspace` |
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
| Computed properties: template-visible, memoized per request, not dispatchable; `computed(cache, persist, seconds, key)` reads the stored value before the render and writes the value it computed | done | `cargo test --lib component`, `tests/ui/pass_computed.rs`, `tests/browser/livewire.spec.ts` |
| Server events: `__dispatch` resolves a declared listener, then the action allowlist | done | `tests/livewire.rs` |
| JSON actions: `memo.json`, aligned `returns`, `returnsMeta` with a status | done | `tests/livewire.rs` |
| `memo.async`, `memo.isolate`, and the `transition` effect | done | `tests/livewire.rs` |
| `make:livewire` (and `livewire:make`): module, inline view, optional js/css/test, `--force` | done | `cargo test --lib commands`, `tests/commands.rs` |
| `make:livewire --mfc` names the view `⚡name.livewire` and the module declares the same view; either spelling renders, and `make_command.emoji = false` writes plain names | done | `cargo test --lib commands`, `cargo test --lib registry`, `tests/browser/livewire.spec.ts` |
| A named view resolves as `name`, `⚡name`, `name/index`, `name/⚡index`, `name/name`, or `name/⚡name` | done | `cargo test --lib render`, `tests/browser/livewire.spec.ts` |
| `livewire:config` prints the resolved section | done | `tests/commands.rs` |
| `livewire:form` writes a form struct under `component_path/forms`, filling a published stub when present | done | `tests/commands.rs` |
| `livewire:layout` writes a page layout that loads the runtime | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:convert` moves a component between single-file and module-and-view | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:publish` copies the embedded runtime into `public/vendor/livewire` | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:stubs` publishes the templates `make:livewire` then copies | done | `cargo test --lib commands`, `tests/commands.rs` |
| `livewire:ai` writes `AGENTS-livewire.md` and the skill for omp and Claude Code, and merges a marked section into an existing `AGENTS.md` | done | `cargo test --lib commands` |
| Component modules: `/js/{file}`, `/css/{file}` and `.global.css` routes; `scriptModule`, `childScriptModules`, `styleModule`, `globalStyleModule`; scoped CSS | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/browser/lab.spec.ts` |
| `@script` blocks are captured into `effects.scripts` per component instance; `@assets` into the response `assets` object once per page, skipped when the memo already carries the key; lazy loads run both | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/browser/lab.spec.ts`, `tests/browser/livewire.spec.ts` |
| Protocol fixtures: the envelope, effects, and memo shapes, each citing its pinned PHP source, plus a captured PHP oracle response | done | `tests/protocol.rs`, `tests/fixtures/protocol/php_oracle.json` |
| Hydration: dotted paths, session fields, and `#[livewire(form)]` objects updated by path | done | `tests/forms.rs`, `tests/livewire.rs` |
| `testing::Testable`: mount, set, call, and assert without HTTP, with marker-aware text assertions | done | `src/testing.rs`, `tests/testing.rs` |
| Lifecycle hooks: `registry.hook(..)` sees before/after mount, update, and call | done | `src/hooks.rs`, `tests/testing.rs` |
| Authorization: a per-action policy or a gate registered once on the registry refuses an action, which answers `403` | done | `tests/livewire.rs` |
| Browser suite: two Playwright specs run against the repository fixture application in CI | done | `npx playwright test`, `.github/workflows/ci.yml` |
| Upload rules: `required`, `file`, `image`, `mimes`, `mimetypes`, `max`, `min`, `between`, `size`, and `dimensions` are enforced before the write | done | `cargo test --lib uploads` |
| Validation errors reach the browser through `memo.errors`; `error(field)` sees them on the same render; a JSON action answers `returnsMeta[index].errors` | done | `tests/livewire.rs`, `tests/lab.rs`, `tests/validation.rs` |
| Validation rules: presence, text, numbers, choice, formats, and files (the table in `docs/reference.html`) | done | `tests/validation.rs` |
| Upload settings: any configured disk is accepted, an unknown name stops boot, and `cleanup = false` skips the per-upload trim | done | `cargo test --lib disk_tests`, `cargo test --lib sweep_tests` |
| Lazy and deferred components render a placeholder with `wire:init="__lazyLoad"`, then their view; a page component defers its body the same way; a configured placeholder receives the forwarded attributes and the parent's slot | done | `tests/lab.rs`, `tests/livewire.rs`, `tests/browser/livewire.spec.ts` |
| Forwarded HTML attributes are available to the child view as `{{ attributes }}` and persist in `memo.attributes` | done | `tests/lab.rs` |
| `disable_back_button_cache()` adds `Pragma`, `Expires`, and `Cache-Control` no-store headers | done | `tests/livewire.rs` |
| Islands: the compiler extracts each body; an island action renders only the targeted islands (all sharing a name), a full update skips islands unless `always`, a nested island updates without its parent, and `lazy`/`defer`/`skip` load from `@placeholder`; `with:` values are locals, and a call's `with` overrides them; `stream_island` sends a fragment while the action runs | done | `cargo test --lib compile`, `tests/browser/livewire.spec.ts` |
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
| `Paginator<T>` crosses as a `pgn`-tagged field and the template reads `items` and `last_page` | done | `src/synthesizers/mod.rs`, `tests/livewire.rs` |
| Model synths: `#[livewire(model)]` sends a reference, fetches the row before render, and 404s a missing row; `Option<ModelRef<T>>` crosses as `null` or a key, and `Vec<ModelRef<T>>` as its keys; a list resolves in one `find_many` query; `LazyModel<T>` defers its row and `LazyCollection<T>` its rows to the async phase, one `find_many` for the list | done | `tests/models.rs`, `tests/lab.rs`, `tests/livewire.rs`, `tests/browser/livewire.spec.ts` |
| A streamed answer is a chunked body with `X-Accel-Buffering: no`; `stream_element` and `stream_ref` write element and ref targets; each frame is sent as the action writes it, before the final payload | done | `tests/livewire.rs`, `tests/browser/livewire.spec.ts` |
| Upload rules include `dimensions` (PNG/GIF/JPEG/BMP) and exact `size`, in addition to the earlier list | done | `cargo test --lib uploads` |
| Locale is a request value stored in `memo.locale`, exposed as `{{ locale }}`, and changed with `ComponentContext::set_locale` | done | `tests/lab.rs` |
| Form fields cross as `[object, {"s":"form"}]`; upload fields use the tagged `File` wrapper | done | `tests/livewire.rs`, `tests/lab.rs` |
| Legacy direct `Post`, `Option<Post>`, and `Vec<Post>` hydrate before the synchronous hook when `legacy_model_binding` is on; a default row crosses without a key and hydrates as `Default`, so the first update does not 404 | done | `cargo test --lib models`, `tests/browser/livewire.spec.ts` |
| Tagged synth wrappers provide `wrbl` and `enm` keys for fields that opt in | done | `cargo test --lib tagged_tests` |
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
| S3/disk storage: writes, deletes, previews, and scheduled pruning go through the configured `filesystems` disk; an S3 disk presigns a direct single-file PUT, and `multiple` is refused | done | `cargo test --lib uploads`, `cargo test --lib s3`, `cargo check --features s3` |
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
- **Forwarded HTML attributes are a view helper.** An attribute on a `<livewire:…>` tag that is not
  a mount prop is stored in `memo.attributes` and exposed to the child view as `{{ attributes }}`.
  Upstream's `$attributes` bag is not ported as a mergeable object; a template prints the attributes
  where it wants them.
- **Form and file tags are automatic; wireable, enum, and paginator tags are explicit.** `#[livewire(form)]`
  crosses as a `form` tuple, upload fields use `File` (`fil`), and `Paginator<T>` supplies `pgn`.
  `WireableValue<T>` and `Enum<T>` supply `wrbl` and `enm`.
- **Locale is a Livewire-level request value.** `memo.locale` stores it, `{{ locale }}` renders it,
  and `ComponentContext::set_locale` changes it. The framework has no translator, so this does not
  change framework messages.
- **Back-button cache is opt-in per component.** `disable_back_button_cache()` sets a request-local
  flag; response middleware adds `Pragma`, `Expires`, and `Cache-Control` headers to that response.
- **`computed(tags(..))` is refused.** The framework's cache has no tagged stores, so the option is
  a compile error rather than a silently untagged write.
- **A direct S3 upload keeps the client's extension in its temporary name.** Upstream embeds the
  original name in a `-meta{base64}-.bin` key; this port uses the same `temporary_name` as the local
  path, so the preview handler's extension check still works, and the original name is not
  recoverable from the key.

## Not implemented yet

The protocol and authoring gaps are closed; the differences from upstream are the by-design
deviations above. These file-naming options are not ported:

- `component_locations` and `component_namespaces` are accepted for upstream parity, but the view
  finder does not consult them: component views resolve through the framework's view roots and
  namespaces.
- The finder does not try an emoji on a directory or upstream's multi-file directory forms; a view
  component here is a file, and the index/self-named forms carry the emoji on the file.
- `@placeholder` must be a top-level block of the island, and `memo.islands` is not written (the
  vendored build does not read it).
- An island body is compiled from the component's template, so at mount it can read a template
  variable declared outside it that its own render cannot; upstream extracts the block into its own
  view and forbids loop and conditional scope.

The protocol fixtures are checked against a response captured from the pinned PHP code
(`tests/fixtures/protocol/php_oracle.json`), not only against its source text.

## Running it

```sh
# the crate
cd livewire-rust
cargo test --workspace --all-features
cargo clippy --workspace --all-targets
npm ci && npm run test:run && npm run build

# the application
cd ../livewire-rust-live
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
