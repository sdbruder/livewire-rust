# Getting started

Four files: a dependency, a provider line, a component, and a page that mounts it.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i32,
    #[livewire(locked)]
    pub id: String,
}

#[component]
impl Counter {
    pub fn increment(&mut self) {
        self.count += 1;
    }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/counter)

The frame runs the deployed lab; each button below is a round trip that posts a signed snapshot and morphs the HTML.

## Requirements

- Rust 1.99 or newer, edition 2024;
- a [Laravel Rust](https://github.com/laravel/rust-framework) application on the framework version this crate pins;
- nothing else. No PHP, no Node, no build step on the server: the browser client is embedded in the crate.

Serving the application locally? [Laser Stack](https://localdev.it/laserstack/) gives a Laravel Rust project a trusted name and certificate, and proxies the vhost to the server the project runs — see [its documentation](https://localdev.it/laserstack/docs.html).

A deployed example plays through every section of this guide:
[the feature lab ↗](https://live.livewirerust.com/).

## Install

```
cargo add livewire-rust
# with model references and pagination, plus one database driver:
cargo add livewire-rust --features database-sqlite
```

Or, in `Cargo.toml` by hand:

```
[dependencies]
livewire-rust = "0.1"
# or, with model references and pagination:
# livewire-rust = { version = "0.1", features = ["database-sqlite"] }
```

The crate ships its documentation as Markdown under `docs/`, so an agent in a project can read the version-matched guide from the cargo registry (`~/.cargo/registry/src/*/livewire-rust-<version>/docs/`). `livewire:ai` adds the skill and a pointer to it. The crate is `livewire-rust`; the library it provides is `livewire`, so the first line of a file that uses it is `use livewire::…`. The manifest pins the framework to an exact version; `Cargo.toml` is authoritative.

## Register the provider

The application adds one provider. Its closure registers the components and any custom behaviour; it runs once, when the provider registers.

```
use livewire::LivewireServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(LivewireServiceProvider::new(
        |components: &mut livewire::ComponentRegistry| {
            components
                .register::<crate::livewire::counter::Counter>("counter")
                .expect("the counter component is registered once");
        },
    ));
})
```

**Startup is strict.** The provider boots only with a valid application encryption key, because that key signs every snapshot, and it reports a missing component directory instead of rendering an empty site later.

## Write a component

A component is a struct plus an annotated impl. The derive maps fields to their wire roles; the impl declares the actions.

```
// src/livewire/counter.rs
use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i32,
    pub step: i32,
    #[livewire(validate(required, max_length(10)))]
    pub label: String,
    #[livewire(locked)]
    pub id: String,
}

#[livewire::component]
impl Counter {
    pub fn increment(&mut self) {
        self.count += self.step;
    }
}
```

The view is a Jinja file beside the other views, named after the component. Its markup must have one root element, which the runtime annotates with `wire:id`, `wire:name`, the snapshot, and the effects.

```
<!-- resources/views/livewire/counter.livewire -->
<div>
  <h2 data-count>{{ count }}</h2>
  <input wire:model.live="step" type="number" min="1">
  <button wire:click="increment">Add</button>
</div>
```

### File names and the ⚡ prefix

A component's markup is a `.livewire` file named after the component. Following upstream Livewire, `make:livewire --mfc` prefixes that file with the counting emoji: `resources/views/livewire/⚡counter.livewire`, and the module declares `#[livewire(view = "livewire.⚡counter")]`. Set `make_command.emoji` to `false`, or pass `--emoji=false`, to write plain names.

The emoji is a file-name convention, not part of the component name. The renderer accepts either spelling: a component that names `livewire.counter` renders `⚡counter.livewire` when that is the file present, so a hand-renamed view keeps working, and the module lookup finds `⚡counter.js` and `⚡counter.css` beside it. It also tries the directory forms `counter/index.livewire`, `counter/⚡index.livewire`, `counter/counter.livewire`, and `counter/⚡counter.livewire`, and upstream's multi-file directory forms where the counting emoji may name the directory: `⚡counter/counter.livewire`, `counter/⚡index/index.livewire`, `counter/⚡counter/counter.livewire`, `counter/index/index.livewire`, and `counter/counter/counter.livewire`.

Two cases cannot carry it. `--sfc` keeps the markup inline in the Rust module, so there is no view file, and `--class` never takes the emoji, as upstream. The module and the test file stay plain because a Rust module name cannot hold `⚡`.

| File | Extension |
| --- | --- |
| component view | `.livewire`, compiled by the Livewire engine |
| ordinary page or layout | `.html`, rendered by Jinja |
| component module | `.rs` |
| browser module | `.js`, `.css`, `.global.css` beside the view or module |
| component test | `tests/<name>.rs` |

Keep component views `.livewire`: the view finder tries the registered engines in order, and a same-named `.html` would be found first and rendered without the Livewire directives.

A multi-file directory form names the view without the emoji: `livewire.folder-view` resolves `resources/views/livewire/⚡folder-view/folder-view.livewire`.

Live example[open ↗](https://live.livewirerust.com/livewire/folder-view)

### Component locations and namespaces

`component_locations` lists extra view-component directories. A non-namespaced view name is searched there in order, before the framework's view root, and an `include` or `extends` in a located view falls back to the same directories. `component_namespaces` maps a namespace to a directory: a view named `namespace::name` resolves inside it, and the provider registers each configured namespace with the framework's views so page layouts and includes can use it too.

```
// Application setup:
.with_config(|config, _| {
    let mut livewire = config.get::<livewire::LivewireConfig>().cloned().unwrap_or_default();
    livewire.component_locations.push("resources/views/located".to_owned());
    livewire.component_namespaces.insert("configured".to_owned(), "resources/views/configured".to_owned());
    config.set(livewire);
})
```

```
// src/livewire/configured_paths.rs
use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(view = "located-card")] // resources/views/located/located-card.livewire
pub struct LocatedCard {
    pub count: i64,
}

#[derive(Default, LivewireComponent)]
#[livewire(view = "configured::card")] // resources/views/configured/card.livewire
pub struct NamespacedCard {
    pub count: i64,
}
```

Live example[open ↗](https://live.livewirerust.com/livewire/configured-paths)

## Mount it from a page

An ordinary page template embeds the component with `livewire(name, props, key)`:

```
<!-- resources/views/livewire/counter-page.html -->
{% extends "layouts.app" %}
{% block content %}
  {{ livewire("counter", {"count": 5}, "counter-main") }}
{% endblock %}
```

```
// src/routes/web.rs
pub fn routes(route: &mut Router) {
    route.get("/livewire/counter", livewire::counter);
}
```

The handler for that route returns the page view. The styles and scripts inject themselves into HTML responses when `inject_assets` is on; the page may also call `{{ livewire_styles() }}` and `{{ livewire_scripts() }}` itself, and then injection leaves it alone.

## Or render the component as the page

A page component has no surrounding template: its view is a fragment, and `render_page` wraps it in the configured or declared layout.

```
// the page's view: resources/views/livewire/post-browser.livewire
<div>
  <h1>Posts</h1>
</div>
```

Declare the layout on the component's `#[component(layout = "layouts.app", title = "Posts")]`; the class's layout wins, and `component_layout` is the fallback.

```
// the route
pub async fn posts(registry: Inject<Arc<ComponentRegistry>>) -> Response {
    let html = livewire::page::render_page(&registry, "post-browser", Params::default())
        .expect("the page mounts");
    Response::html(html)
}
```

Route parameters and route guards belong to the routing layer; pass what the component needs as props. See [Pages & guards](pages.html).

## Commands

```
laravel make:livewire counter            # module with inline markup
laravel make:livewire pages.posts --mfc  # module beside a .livewire view
laravel livewire:config                  # print the resolved configuration
laravel livewire:publish --assets        # serve the runtime from public/
laravel livewire:ai                      # AGENTS-livewire.md and a skill
```

`--mfc` names the view file with the counting emoji; see [File names and the ⚡ prefix](#file-names).

`livewire:make` is an alias of `make:livewire`. `livewire:ai` writes `AGENTS-livewire.md` and the same `SKILL.md` under `.omp/skills/livewire-rust/` and `.claude/skills/livewire-rust/`, so an agent in the project knows the component shape, the wire contract, the async rules, and the tests before it writes one. An existing `AGENTS.md` is never replaced: the command merges a marked section that points at the new file, and a second run leaves it alone. The rest are in the [reference](reference.html#commands).

## Test it

The crate ships the same path the browser takes: an application test renders the page, reads the snapshot out of the HTML, and posts an update to the real endpoint.

```
#[laravel::test]
async fn a_click_increments_the_counter(app: Application) {
    let page = parse(&app.get("/livewire/counter").await.text());

    let response = app
        .post(&page.update_uri)
        .header("x-livewire", "1")
        .json(update(&page, &page.snapshot,
             json!({"step": 2}),
             json!([{"method": "increment", "params": [], "metadata": {}}])))
        .await;

    response.assert_ok();
}
```

Single components can also be driven directly through the testing harness, which mounts, runs an action, and asserts on the result: `assert_set`, `assert_see`, `assert_dont_see`, `assert_dispatched`, `assert_redirected_to`.

## Configuration

Every setting has the upstream default. An application overrides any of them with a `LivewireConfig` section in its own configuration; without one, `LivewireConfig::of` returns the defaults. The full table is in the [reference](reference.html#config).

[Components](components.html)
[Protocol internals](internals.html)
