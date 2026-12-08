# Livewire for Rust

This project uses `livewire-rust` (library name `livewire`): server-rendered components whose state
lives in a signed snapshot, updated through one endpoint by the vendored Livewire 4 runtime.

## The shape of a component

```rust
use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i64,
}

#[component]
impl Counter {
    pub fn mount(&mut self) { self.count = 0; }
    pub fn increment(&mut self, by: i64) { self.count += by; }
}
```

- The struct derives `Default` and `LivewireComponent`, uses named, non-generic fields, and is
  never constructed by hand: a request rebuilds it from the snapshot.
- The `#[component]` impl's public methods are the actions the browser may call. The view is a
  Jinja `.livewire` file named by `#[livewire(view = "..")]`.
- Fields the browser must not send use `#[livewire(skip)]` (never on the wire) or
  `#[livewire(locked)]` (readable, not writable).

## Rules that keep a component correct

- **Async work goes in an `async fn` action.** The framework awaits the body before it renders, so
  the template never reads half-finished state. Never block the render on I/O.
- **Validate where the data is used.** Call `context.validate([("field", Rule::..)])` in the action
  that commits; the errors come back in the same response and the view reads `error("field")`.
- **Authorize the action**, with `#[livewire(authorize(path::to::policy))]` or a registered gate.
  A refused action changes nothing.
- **Keep shareable state in the URL** with `#[livewire(url)]` (and `as = "page"` for a page).
- **Send references, not rows.** A model field is `#[livewire(model)] ModelRef<T>`; a list keeps
  row structs, not models.
- **Reset on a narrower query**: a filter change goes back to page one.
- **Test the protocol surface** with the in-process `Testable` harness: mount, update, call.

## Where the details are

- Skill: `.omp/skills/livewire-rust/SKILL.md` and `.claude/skills/livewire-rust/SKILL.md`
- Shipped guide: `~/.cargo/registry/src/*/livewire-rust-<version>/docs/*.md`
- Docs: https://livewirerust.com/
- Recipes (real patterns beside live examples): https://livewirerust.com/recipes.html
- Live examples: https://live.livewirerust.com/
