# Changelog

All notable changes to this project. The format follows [Keep a Changelog](https://keepachangelog.com/1.1.0/),
and the project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The example's home page is the feature lab; the three framework pages it replaced are gone.

- The feature lab: `laravel-rust`'s `/livewire/lab`, fifteen sections over every capability, deployed
  at <https://livewire-rust-example.bruder.com.br/livewire/lab> with its own browser suite.

### Fixed

- A child's later updates keep the parent's slot: the update context carries `memo.slots` into the
  snapshot it signs, so `{{ slot }}` no longer renders as `undefined` on the second action.

- A renderless, JSON, or redirecting answer carries the signed snapshot; it used to omit it, and the
  client failed parsing `undefined`.
- `ComponentContext::xjs` emits the `{expression, params}` list the client iterates; a bare string
  crashed `supportJsEvaluation`.
- The derive allows the lints its generated bodies trigger, so a component whose fields are all
  skipped no longer warns `unreachable expression` in every consumer crate.

### Changed

- Every page links the stylesheet with a content hash (`style.css?v=…`), so a change to the CSS
  reaches a returning browser immediately instead of waiting out GitHub Pages' ten-minute cache.
- The site's primary colour is violet (`#7c3aed`, `#6d28d9` in light mode) instead of Livewire's pink, and
  the primary button carries white text.
- The overview page now carries the release's four tables as first-class sections: the features, the
  known shortcomings with their consequences, the ordered path to parity, and the differences that
  are inherent to the platform. The reference matrix links each of them.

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
