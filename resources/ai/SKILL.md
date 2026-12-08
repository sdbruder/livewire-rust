---
name: livewire-rust
description: Write, change, and debug Livewire components in a Laravel for Rust application: the component shape, the wire contract, async actions, validation, authorization, events, models, uploads, page components, and tests.
---

# Livewire for Rust

Use this skill whenever you add, change, or debug a component in a project that depends on
`livewire-rust`. The crate provides the library `livewire`; the browser runtime is Livewire 4's,
vendored unchanged, so the wire contract is not yours to redesign.

## A component

```rust
use livewire::{LivewireComponent, component};
use livewire::component::ComponentContext;

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    /// On the wire and writable by the browser.
    pub count: i64,
    /// Never serialized, never accepted from the browser.
    #[livewire(skip)]
    pub mounts: u32,
}

#[component]
impl Counter {
    pub fn mount(&mut self) { self.mounts += 1; }

    /// An action: the browser calls it with `wire:click="increment(by: 2)"`.
    pub fn increment(&mut self, by: i64) {
        self.count += by;
    }

    /// An async action: the framework awaits it before the render.
    pub async fn save(&mut self) -> Result<(), livewire::error::LivewireError> {
        // a query, a job, a stream
        Ok(())
    }
}
```

- `Default` is required; fields are named, not generic. A request rebuilds the struct from the
  snapshot, then applies the browser's changes.
- Public methods of the `#[component]` impl are actions. A method is private to the component if
  it is not `pub`.
- The view is a Jinja `.livewire` file. It renders one root element; wire attributes are injected
  into it.

## The view

```html
<div class="card">
    <input type="text" wire:model.live="count">
    <button type="button" wire:click="increment(by: 1)">Add</button>
    <span data-count="{{ count }}">{{ count }}</span>
    {% if error("count") %}<p class="error">{{ error("count") }}</p>{% endif %}
</div>
```

- `wire:model` binds a field; `.live` sends on input, `.debounce.300ms` waits, `.blur` sends on
  blur.
- `wire:click`, `wire:submit`, `wire:change`, `wire:keydown.enter` call actions.
- `{{ value }}` is escaped; `laravel::view::Html` marks trusted markup.
- The engine has no `is empty` test: use `{% if not items %}`.

## Async

- An `async fn` action is awaited before the render. Put the query, the job, the stream there.
- `#[livewire(async)]` lets the browser send a call ahead of the others, so a slow body starts
  first.
- Streaming: call `context.stream(markup)` while the action runs; the browser receives frames and
  the final response closes the stream.
- Deferring: `#[component(defer)]` renders a placeholder first and loads the body through the
  `__lazyLoad` update.

## Validation

```rust
pub fn save(&mut self, context: &mut ComponentContext) {
    context.validate([("name", Rule::required()), ("email", Rule::email())]);
    // runs only when valid
}
```

- Validate in the committing action, not on every keystroke.
- The view reads `error("field")`; the messages are in the snapshot's memo.

## Authorization

```rust
#[livewire(authorize(crate::policies::can_edit))]
pub fn edit(&mut self) { /* .. */ }
```

- A policy path takes the component and the context; a gate is registered once with
  `components.gate("name", |request| async { .. })`.
- A refused action answers `403` and changes nothing.

## Events

- `#[livewire(on = "refresh")]` listens; the method name is the event by default.
- `context.dispatch("name", payload)` and `context.dispatch_self(..)` send to the browser.
- `context.xjs("js")` runs a statement in the browser.

## Models, uploads, pages

- `#[livewire(model)] pub post: ModelRef<Post>` crosses as class and key; the pipeline fetches the
  row before the hooks and the render. The class comes from the Rust type, never from the request.
- `#[livewire(upload)] pub file: Option<UploadedFile>` uses the upload endpoint; the field holds
  the reference.
- A page component renders the whole document:
  `#[component(layout = "layouts.app", title = "Posts")]`, and its view extends the layout.
- `#[livewire(url)]` keeps a field in the query string; `as = "page"` names the parameter.

## Testing

```rust
#[test]
fn the_counter_adds() {
    let mut test = Testable::new(Counter::default());
    test.mount();
    test.call("increment", json!({ "by": 3 }));
    assert_eq!(test.instance().count, 3);
}
```

- `Testable` mounts the component with the real protocol in-process: no server, no browser.
- Assert on the instance for state and on the markup for the view.

## Gotchas

- The framework dependency is renamed to `laravel` in every manifest; a second copy without
  `package = ".."` collides with `E0464`.
- `computed` is per-request memoization only; `computed(persist, cache, ..)` is refused at compile
  time.
- A macro action that returns a `Result` must spell `Result<T, livewire::error::LivewireError>`:
  the alias `component::Result<T>` is not detected as a fallible action.
- A modelable child's snapshot must carry `memo.slots`, signed, or its next action crashes the
  dialog.
- `cargo fmt` reflows text: a scripted patch must assert its anchor matched.
- Run `cargo clippy --workspace --all-targets --all-features -- -D warnings` and the crate's
  tests; the public surface is documented and `unsafe` is forbidden.

## Reference

- Shipped guide: `~/.cargo/registry/src/*/livewire-rust-<version>/docs/*.md` (version-matched)
- Docs: https://livewirerust.com/
- Recipes: https://livewirerust.com/recipes.html
- Live examples: https://live.livewirerust.com/
