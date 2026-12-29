# Changelog

All notable changes to this project. The format follows [Keep a Changelog](https://keepachangelog.com/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.24] 2026-12-29

Security hardening ported from upstream Livewire's response to GHSA-cj62-77f8-5j8p.

### Security

- A form object update keeps the synthesizer metadata of the server's previous state. A
  `__meta__` inside an update payload, or a dotted update path through it, no longer reaches a
  synthesizer's hydration. The port has no dynamic synthesizer or class selection, so the
  upstream advisory's class-instantiation path does not exist here.
- The update endpoint accepts only a JSON media type: `application/json` or an
  `application/*+json` type, with parameters allowed. A content type whose parameters contain
  `/json`, such as a multipart boundary, answers `404`.

## [0.1.23] 2026-12-28

Query strings, keyless children, and child validation.

### Fixed

- A `url` field reads the page's own query on a page request. The `Referer` header was read first,
  so a link from `/results?page=1` to `/results?page=2` mounted page 1.
- A text `url` field keeps a value that reads as JSON, such as `?q=2024` or `?q=true`.
- `url` fields decode nested and bracketed query parameters and arrays, partial objects and
  arrays merge over the field's default, a repeated key keeps its last value, and an empty or
  `null` value keeps the default of a nullable non-text field.
- A nested component without a key keeps its instance when its parent updates, including a
  conditional sibling or one inside an island. Its key is derived at compile time from its template
  position.
- A normal render records only the nested components it rendered, so a removed child leaves
  `memo.children`; a skipped render keeps the previous children. A child skips its own render
  when its parent drops it in the same request.
- Child snapshots record their parent ID and key, and a child updated beside a parent that stubbed
  it must match them. Child map tags and IDs from the client are validated before use.

### Thanks

- [Morteza Negahi](https://github.com/m-negahi) (`m-negahi`) reported the query-string and
  keyless-child bugs and contributed the tests.

## [0.1.22] 2026-12-28

Laravel Rust 0.7.0.

### Changed

- The framework pin moves from `=0.5.0` to `=0.7.0`, so an application must run Laravel Rust
  0.7.0 beside the crate. The 0.5 line still gets 0.1.21 from the registry.
- No crate source changes were needed for the 0.6 and 0.7 breaking items.

## [0.1.21] 2026-12-23

Laravel Rust 0.5.0.

### Changed

- The framework pin moves from `=0.4.0` to `=0.5.0`, so an application must run Laravel Rust
  0.5.0 beside the crate. The 0.4 line still gets 0.1.20 from the registry.

## [0.1.20] 2026-12-19

Livewire 4.4.13 parity: lazy placeholders, nested uploads, and mount redirects.

### Added

- A page component whose mount hook adds a `redirect` effect answers a page request with HTTP `302`
  and `Location`, even when the request carries `X-Livewire`; the component view is skipped. On the
  update endpoint the redirect stays an effect.
- Uploads reach nested dotted fields such as `form.attachment`; `_finishUpload` appends multiple
  uploads to an existing array when `append` is true and appends a single upload to an array field;
  `_removeUpload` removes matching entries from an array field or clears a scalar field.

### Changed

- The vendored browser runtime is synced to Livewire v4.4.13 (`d51410ae`): `wire:navigate` hands
  non-HTML responses to the browser instead of swapping them into the document.

### Fixed

- A lazy or deferred placeholder refuses any update or call other than `__lazyLoad` with `419`
  (the framework debug page in debug mode), as upstream Livewire 4.4.12 does.

## [0.1.19] 2026-12-16

Islands and the last four gaps closed.

### Added

- `#[livewire(computed(cache|persist, tags(..)))]` keys the cached value by each tag's current
  generation, and `livewire::computed::flush_tags(..)` invalidates every value that carries a
  flushed tag.
- `component_locations` and `component_namespaces` drive component view lookup: locations are
  searched in order before the framework's view root, template includes fall back to them, and a
  configured namespace is registered with the framework's views.
- The view finder accepts the counting emoji on a directory and upstream's multi-file directory
  forms (`⚡name/name`, `name/⚡index/index`, `name/⚡name/name`, `name/index/index`, and
  `name/name/name`).
- Islands write `memo.islands` in source order, and `@placeholder` may sit inside a conditional:
  the placeholder render stops at the first reached `@endplaceholder` as upstream does.

### Changed

- The `livewire-rust-macros` crate moves to 0.1.2 for the generated tagged cache keys.

## [0.1.18] 2026-12-16

Laravel Rust 0.4.0.

### Changed

- The framework pin moves from `=0.3.0` to `=0.4.0`, so an application must run Laravel Rust
  0.4.0 beside the crate. The 0.3 line still gets 0.1.17 from the registry.

## [0.1.17] 2026-12-12

Islands, rendered like upstream.

### Added

- `make:livewire --emoji=true|false` overrides `make_command.emoji` for one run.
- Islands accept `with: {'name': expression}`, and `$wire.$island(name, {with})` overrides those values for one call.
- A component view may also live as `name/index.livewire` or `name/name.livewire`, with the counting
  emoji on the file.
- `stream_island(context, name, mode)` sends an island fragment while the action runs.
- Island bodies render separately at mount too, so a template local declared outside an island is
  never visible inside it.

### Fixed

- A `@placeholder` that is not a top-level block of its island, or is missing `@endplaceholder`,
  stops the render with a clear error instead of unbalancing the template.
- Islands re-render like upstream: an island action renders only the extracted island body (every
  island sharing its name), a full update skips islands unless `always`, a nested island updates
  without its parent, and `lazy`/`defer`/`skip` islands load from `@placeholder`.

### Documented

- The site and the reference list the four remaining gaps and why each remains:
  `computed(tags(..))`, `component_locations`/`component_namespaces`, the counting emoji on a
  directory, and a top-level `@placeholder`/`memo.islands`.

## [0.1.16] 2026-12-12

Upstream file naming: the counting emoji on views.

### Added

- `make:livewire --mfc` names the view `⚡name.livewire` and the module declares the same view,
  following upstream's counting-emoji convention. `make_command.emoji = false` writes plain names.
  The renderer and the module lookup accept either spelling, so a hand-renamed view keeps working.

### Changed

- The reference states that `component_locations` and `component_namespaces` are accepted for
  upstream parity but do not drive view lookup; the finder resolves through the framework's view
  roots. The guide documents the file extensions and the emoji rules.

## [0.1.15] 2026-12-09

Laravel Rust 0.3.0.

### Changed

- The framework pin moves from `=0.2.0` to `=0.3.0`, so an application must run Laravel Rust
  0.3.0 beside the crate. The 0.2 line still gets 0.1.14 from the registry.
- A missing or stale CSRF token on the update endpoint now answers `403` with
  `X-CSRF-Error: token-mismatch`, the framework's 0.3.0 behaviour, instead of `419`.

## [0.1.14] 2026-12-08

Documentation for agents, shipped with the crate.

### Added

- `livewire:ai` writes `AGENTS-livewire.md` and the same `SKILL.md` under `.omp/skills/livewire-rust/`
  and `.claude/skills/livewire-rust/`, so an agent in a project knows the component shape, the async
  rules, validation, authorization, and the tests before it writes one. An existing `AGENTS.md` is
  never replaced: the command merges a marked section that points at the new file.
- The guide ships as Markdown under `docs/`, generated from the site with `scripts/docs-md.py`, so an
  agent reads the version-matched pages from the cargo registry; `scripts/check.sh` fails when the
  set is stale.

### Fixed

- `Testable` starts each mount and update from a fresh request, so a computed value recomputes after a `set`.

## [0.1.13] 2026-12-07

Async state, direct S3 uploads, and a verified protocol.

### Added

- `#[livewire(computed(cache, persist, seconds, key))]` reads the stored value before the render and
  writes the value the render computed; `cache` keys by component name, `persist` by component ID,
  and `tags` is refused because the framework's cache has no tagged stores.
- `LazyModel<T>` and `LazyCollection<T>` cross the wire as keys and fetch their rows in the update's
  async phase, one `find_many` for a collection.
- A page component with `lazy` or `defer` answers with its placeholder in the layout, then renders
  its body on the update the placeholder asks for.
- A bare legacy model field (`Post`, not `Option<Post>`) crosses a default row without a key and
  hydrates as `Default`, so the first update no longer queries key zero and answers `404`.
- List model references resolve with one `find_many` query instead of one query per row.
- Legacy direct `Option<Post>` and `Vec<Post>` fields hydrate before the synchronous hook when
  `legacy_model_binding` is enabled.
- An S3 temporary upload disk presigns a direct single-file PUT; the browser uploads to the bucket
  and the bytes never cross the application, while `multiple` is refused with upstream's message.
- Streamed frames reach the browser as the action writes them; the handler starts the event stream
  on the first frame and appends the final payload when the batch finishes.
- Streaming uses a chunked body with `X-Accel-Buffering: no`; `stream_element` and `stream_ref` write
  element and ref frames.
- Upload rules interpret `dimensions` for PNG, GIF, JPEG, and BMP headers, and the exact `size` rule.
- `#[livewire(form)]` fields cross as a tagged `form` tuple; upload fields use the tagged `File` wrapper.
- Tagged `Form`, `File`, `WireableValue`, and `Enum` synthesizers provide the `form`, `fil`, `wrbl`, and `enm` keys.
- `Paginator<T>` fields cross as a `pgn`-tagged value and the demo pages through the wrapper.
- Forwarded HTML attributes are available to a component view as `{{ attributes }}` and survive
  updates in `memo.attributes`; a configured placeholder view receives them too.
- A configured `component_placeholder` can print the parent's `{{ slot }}`.
- The request locale is stored in `memo.locale`, exposed as `{{ locale }}`, and changed with
  `ComponentContext::set_locale`.
- `disable_back_button_cache()` and `enable_back_button_cache()` add or clear the no-store response
  headers for a page.
- The protocol fixtures are checked against a response captured from the pinned PHP code
  (`tests/fixtures/protocol/php_oracle.json`): the mount and update envelopes, their memo keys, the
  signed bytes, and the update effects.

## [0.1.12] 2026-12-06

Signed uploads, S3 storage, pagination actions, and the browser suite.

### Added

- Temporary uploads go through the application's configured `filesystems` disk, so an S3 disk
  stores, serves, and deletes them; previews redirect to a bucket temporary URL.
- The `s3` feature enables `livewire:configure-s3-upload-cleanup`, which adds a one-day lifecycle
  rule for `livewire-tmp/` and keeps the bucket's existing rules.
- The browser suite runs in CI against a self-contained fixture application under
  `tests/fixtures/app`; `scripts/e2e-db.sh` prepares its isolated SQLite database.
- A configured `component_placeholder` view now renders the lazy placeholder, instead of the
  value being ignored.
- `#[component(paginate)]` plus the `WithPagination` trait publishes `nextPage`, `previousPage`,
  `gotoPage`, and `resetPage`, so a paging component no longer writes those wrappers.
- Uploads enforce the configured file rules: `required`, `file`, `image`, `mimes`, `mimetypes`,
  `max`, `min`, and `between`.
- An authorization gate is registered once on `ComponentRegistry` and reused by any action with
  `#[livewire(authorize(gate("name")))]`; an unknown gate refuses the action.
- Page components wrap themselves: `page::render_page` honors `#[component(layout = "...", title = "...")]` with `component_layout` as the fallback, and passes the fragment as the layout's `content`.
- `livewire:form <name>` writes a form struct under the component path, filling a published
  `stubs/livewire/form.rs.stub` when one exists.

### Fixed

- `@script` and `@assets` blocks are captured instead of printed inline: a component mounted by an
  update, or by a lazy load, now runs its script and loads its asset. Scripts travel in
  `effects.scripts` once per component instance, assets in the response-level `assets` object once
  per page, and the memo carries the keys forward.
- The update handler and the renderer use the same request-local `LivewireRequest`. Before, the
  response `assets` object was read from an instance the render never wrote, and the checksum
  failure allowance was accounted on a separate one.
- The asset-injection middleware drops the `content-length` copied from the response it rewrites,
  so hyper no longer aborts an HTML response whose body grew.

### Changed

- A temporary file reference is signed. The upload endpoint answers `<token>:<name>`, and
  `_finishUpload` refuses a reference whose token does not hold with `403`, as upstream does. The
  component's field holds the bare temporary name.
- A preview URL is signed and expires; `livewire_preview_url(name)` builds it in a template and
  `livewire::uploads::preview_url(name)` in Rust. A missing or invalid signature answers `401`.
- `_uploadErrored` records the browser's `422` message in `memo.errors`; the upload endpoint now
  returns the validator's `errors.files.N` shape, so the field shows the real failure.

## [0.1.11] 2026-12-05

A child mounted without slot content renders.

### Fixed

- A component view that prints its default slot (`{{ slot }}`) when the parent tag carried no
  content sees an empty value, as Blade always defines it. Before, the undefined value failed the
  render with a `500` while the child mounted.

### Changed

- A view that fails to render reports `Unable to render component's view`, not "find": the view was
  found, and its error follows.

## [0.1.10] 2026-12-05

Components that ship a script or stylesheet now load it.

### Added

- Dehydrate announces a component's modules with the CRC-32 of the file's modification time:
  `scriptModule` on mount and on a lazy load, `styleModule` and `globalStyleModule` on mount, and
  `childScriptModules` for children mounted while an ancestor updates.
- The scoped stylesheet route serves the file wrapped in `[wire:name="…"] { … }`, so a rule cannot
  leak into the rest of the page.

## [0.1.9] 2026-12-05

A child's rerender keeps its modelable binding correct.

### Fixed

- The update response writes `x-modelable="$wire.<child field>"` from the binding map's value. It
  used the map's key, so a child that bound `name => value` re-emitted `x-modelable="$wire.name"`
  and the Alpine modelable code called a method the child does not have after the first update.

## [0.1.8] 2026-12-05

The binding's wire shape matches upstream.

### Fixed

- `memo.bindings` maps the parent path to the child field (`{"name": "value"}`), as upstream writes
  it, and `bindingsDirectives` still names the directive and its `$parent` expression. The demo's
  parent gained a `wire:model` input beside the server value, so the two-way Alpine sync is visible.

## [0.1.7] 2026-12-05

A child field binds to its parent's value.

### Added

- `wire:model` on a child whose component declares `#[livewire(modelable)]` records
  `memo.bindings` and `bindingsDirectives`, injects `x-model`/`x-modelable` into the child's root,
  seeds the field from the parent on mount, and takes a parent value committed in the same batch.
- The demo renders a bound pair at `/livewire/modelable`.

## [0.1.6] 2026-12-05

## [0.1.6] 2026-12-05

A `model` field may declare a nullable relation or a list.

### Added

- `Option<ModelRef<T>>` crosses as `null` or a key and hydrates back to `None`; the pipeline
  fetches a present key before the render.
- `Vec<ModelRef<T>>` crosses as its keys; every unresolved row is fetched, in order, before the
  render.
- The demo application renders both shapes at `/livewire/model-shapes`.

## [0.1.5] 2026-12-05

## [0.1.5] 2026-12-05

Forms get the rule table they expect, and uploads read the settings they declare.

### Added

- `#[livewire(validate(..))]` maps a broad rule set onto the framework's rules: presence, text,
  numbers, choice, formats, and files. A rule outside the table is a compile error that names the
  reference page. See `docs/reference.html#validation` for the list.
- A failed validation feeds the `error(field)` template helper on the same render, so the message is
  in the server HTML; a JSON action answers its errors in `returnsMeta[index].errors`.

### Changed

- `temporary_file_upload.cleanup = false` skips the byte trim on each upload, leaving deletion to
  the application's schedule.
- `temporary_file_upload.disk` is read: only `local` is supported, and another name stops boot with
  a message instead of silently storing elsewhere.

## [0.1.4] 2026-12-05

## [0.1.4] 2026-12-05

Laravel Rust 0.2.0.

### Changed

- The framework pin moves from `=0.1.4` to `=0.2.0`, so an application must run Laravel Rust
  0.2.0 beside the crate. The 0.1 line still gets 0.1.3 from the registry.
- The migrations macro moved to module level upstream (`laravel::db::migrations!(fn migrations =
  "database/migrations")` and `with_migrations(migrations())`); the guide and the example app show
  the new form.
- The view engine converts JSON with its own helper, because `laravel_http::view::json_value` is no
  longer public in 0.2.0. Template output is unchanged.

## [0.1.3] 2026-12-05

The crate is on crates.io. No library behaviour changed: 0.1.2's code, with the metadata a registry
needs and the install instructions that a released crate makes possible.

### Changed

- `livewire-rust` is published on crates.io, and so is `livewire-rust-macros`; `cargo add
  livewire-rust` installs both.
- The manifest names the repository, homepage, and documentation, so the registry page links the
  source, the guide, and the deployed lab.
- The guide and the README install from crates.io instead of a local path.
- The guide describes the fragment-and-layout model of page components and lists the upload
  safeguards.

## [0.1.2] 2026-12-05

The upload endpoint is public, so it now treats a visitor's bytes as a stranger's.

### Added

- `uploads::trim(directory, max_bytes, unused)` deletes abandoned files, then the oldest until the
  directory fits. Every successful upload runs it, so a burst cannot fill the disk between
  scheduled cleanups.

### Fixed

- A preview answers with `X-Content-Type-Options: nosniff`, `Content-Security-Policy:
  default-src 'none'; sandbox`, and a sanitized `Content-Disposition`; an uploaded SVG can no longer
  run script when opened, and the browser cannot guess a type.
- The page-component deviation is documented: `page::render_page` returns the component's fragment,
  which the route wraps in the layout, so an update morphs the fragment and never the document.

### Changed

- The site's header links the live example on every page.

## [0.1.1] 2026-12-05

A patch release: the defects the feature lab exposed, and the helper they needed.

### Added

- `ComponentContext::xjs(expression)` queues a JavaScript evaluation as an `{expression, params}`
  entry, the shape the client's `supportJsEvaluation` iterates.

### Fixed

- A renderless, JSON, or redirecting answer carries the signed snapshot; it used to omit it, and the
  client failed parsing `undefined`.
- `xjs` is a list, not a bare string: the effect no longer crashes the client's evaluation pass.
- A child's later updates keep the parent's slot. The update context carries `memo.slots` into the
  signed snapshot, so `{{ slot }}` no longer renders as `undefined` on the second action — the bug
  that covered the page with the client's error dialog.
- The derive allows the lints its generated bodies trigger, so a component whose fields are all
  skipped no longer warns `unreachable expression` in every consumer crate.

### Changed

- The site's front page carries the release's four lists as first-class sections, the palette is
  violet, and the stylesheet is content-hashed so a change reaches a returning browser at once.
- The example's home page is the feature lab: fifteen sections over every capability, deployed at
  <https://livewire-rust-example.bruder.com.br/>.

## [0.1.0] 2026-12-04

The first release. Livewire 4.x, pinned at the upstream commit `e8ffabe` (2026-12-01), as a Rust
crate for [Laravel Rust](https://github.com/laravel/rust-framework): typed components, Jinja views,
and the upstream JavaScript client, unchanged.

- Site: <https://localdev.it/livewire-rust/>
- Documentation: <https://localdev.it/livewire-rust/docs.html>
- What is tested, and where: [`STATUS.md`](STATUS.md)

### Features

**The protocol.** Snapshot envelope `{data, memo, checksum}` with children always an object;
HMAC-SHA256 over the snapshot minus `checksum` and `memo.children`; release tokens
`a-{app}-{component}`; the 10-per-10-minute checksum-failure allowance; the four payload limits
(`max_size`, `max_nesting_depth`, `max_calls`, `max_components`); and the 404/419/429/500 split with
upstream's messages, plus 401/403/422 for uploads.

**Components.** `#[derive(LivewireComponent)]` generating the wire field table from declaration
order, with `skip`, `locked`, `modelable`, `reactive`, `synth`, `session`, `url(as, use, always_show,
except)`, `validate(..)`, `form`, and `view`/`inline`. `#[livewire::component]` generating lifecycle
forwarding, action dispatch, listeners, `renderless`, `json`, `async`, `isolate`, `authorize`, and
`computed`. Dotted updates with removals, missing-object creation, a depth guard, and locked-field
rejection.

**Rendering.** A `.livewire` engine over MiniJinja with the framework's helpers, `livewire:name`
compilation, `@this`, `@entangle`, `@assets`, `@script`, `@island`, `@teleport`, `@persist`; morph
markers and derived wire keys; root-tag injection with `lol_html` without reformatting; escaped
snapshot and effects in the root tag.

**Interactions.** Typed action parameters, `$refresh`/`$set`/`$commit` and the other internal
calls, validation into `memo.errors` (a list per field, as the client reads it), events with
listeners and dispatches, `xjs`/`js`, JSON returns with `returnsMeta`, authorization answering 403,
redirects (`redirect`, `back`, intended), downloads as base64, and streamed answers whose frames
precede the final payload.

**Composition.** Nested components with `memo.children`, slots as child fragments, reactive props
with `{skip:true,id}`, lazy and deferred placeholders behind `__lazyLoad`, islands behind
`__lazyLoadIsland` with fragment effects, `@script`/`@assets` running once per component type,
per-component JS and CSS module endpoints, and single-file or module-and-view components with
`livewire:convert` between them.

**Persistence.** `#[livewire(model)]` with `ModelRef<T>` behind the `database` feature, fetched
before render and 404 on a missing row; pagination over the framework's `paginate`; computed
properties memoized per request, template-visible and not dispatchable.

**Pages and guards.** `page::render_page` mounts a component whose view extends the layout; the page's
path, method, and origin are recorded in the snapshot for every method that renders it; an update
from another origin answers 404; `PersistentMiddleware` guards run on every update of the page they
name.

**Uploads and maintenance.** Signed temporary uploads on the local disk, previews limited by
extension, the four upload actions with their dispatches, `livewire-file:` values, the configured
throttle on the endpoint, `livewire::uploads::prune` for the schedule, and
`livewire:configure-s3-upload-cleanup` answering what upstream answers for a non-S3 disk.

**Commands and testing.** `make:livewire` (and `livewire:make`) with `--class`, `--sfc`, `--mfc`,
`--inline`, `--js`, `--css`, `--test`, `--force`, `--path`; `livewire:config`, `livewire:layout`,
`livewire:convert`, `livewire:publish`, `livewire:stubs`,
`livewire:configure-s3-upload-cleanup`. The `testing::Testable` harness mounts, sets, calls, and
asserts without HTTP; the HTTP tests drive the real endpoint with the real checksum.

**Frontend.** The upstream runtime and its Vitest suite vendored and built deterministically; the
normal, CSP, and minified bundles and their source maps served from the crate; `inject_assets` that
never doubles an explicit helper; CSRF and the script configuration in the page.

### Known shortcomings

These are accepted gaps, each visible in the source and recorded in `STATUS.md`:

- `#[livewire(modelable)]` is parsed and `memo.bindings` is read, but nothing writes it: a modelable
  child behaves as an ordinary child.
- The component JS/CSS module endpoints exist, but no `scriptModule`/`styleModule` effect is
  emitted, so a render does not load a module.
- `component_layout` and the `layout`/`title` class options are inert: a page component extends its
  layout in its own view.
- `temporary_file_upload.disk` and `.cleanup` are not read; the local disk and the schedule are fixed.
- `livewire:form` and `livewire:attribute` are absent. Form objects themselves work (a nested struct
  with `#[livewire(form)]`); what is missing is the generator, and an attribute class has no
  analogue in Rust, where behaviour is a macro.
- S3 storage is absent: presigned uploads and the bucket-lifecycle branch of the cleanup command.
- Blade's validation helpers (`@error`, old input in the template) have no Jinja equivalent yet.
- `Option<ModelRef<T>>` and `Vec<ModelRef<T>>` are refused by the macro.
- The protocol fixtures cite the pinned PHP sources; no PHP application was executed to produce them.
- Only `max:<kilobytes>` of the upload rules is read.

### Path to feature parity

1. `livewire:form`: write the form struct the `#[livewire(form)]` field expects.
2. Module effects: emit `scriptModule`, `childScriptModules`, `styleModule`, `globalStyleModule`.
3. `modelable`: write `memo.bindings` and `bindingsDirectives`, then partition parent and child
   updates.
4. `component_layout`: wrap a page component that does not extend a layout.
5. Upload settings: read `disk` and `cleanup`; add S3 presigning and the lifecycle branch.
6. Template validation helpers: `@error` and old input in Jinja.
7. A PHP oracle run for the protocol fixtures, if the PHP dependencies can be installed.
8. `Option<ModelRef<T>>` and `Vec<ModelRef<T>>` hydration.

### Inherent to the platform

These will not converge on PHP, because Rust is not PHP:

- **A component is a type.** No reflection and no class names from input: the wire never names a
  class to instantiate, so the field's Rust type is the allowlist and an unknown type is a 422 or a
  419 where upstream is a 500.
- **Behaviour is a macro, not an attribute class.** `wire:model` modifiers are client features; the
  server's options are generated by `#[livewire(..)]` at compile time. A runtime attribute registry
  does not exist.
- **Views are Jinja.** `{% if %}`/`{% for %}` replace Blade directives; morph markers come from the
  preprocessor; there is no `@php` and no Blade component syntax.
- **No container resolution inside actions.** Services arrive as parameters the framework injects,
  or are resolved explicitly; PHP's implicit dependency injection has no counterpart.
- **Snapshots are runtime-specific.** A Rust snapshot cannot be driven by a PHP server or the
  reverse. The envelope, the checksum algorithm, and the client contract match; the state does not
  travel between runtimes.
- **Request state is request-local.** Where PHP uses statics and weak maps, this crate stores state
  per HTTP request; concurrency is Tokio's, and nothing is process-global.
- **Maintenance is Rust.** The upload cleanup is a scheduled task in the application's own
  `with_schedule`, not a PHP console file that a command edits.
- **Commands generate Rust.** `make:livewire`, `livewire:layout`, and `livewire:convert` write Rust
  modules and `.livewire` views, with the same names, options, and conflict rules.

### Verification

`cargo test --workspace --all-features` and the crate's check script (format, features, clippy with
`-D warnings`, docs, tests) pass; the vendored runtime's 115 Vitest tests pass; the eight Playwright
specs drive the demo application in Chromium with no console errors; the demo application's 68 tests
pass, including the browser protocol, uploads, streams, pages, guards, and concurrency.
