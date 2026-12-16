# Properties

Fields are the state on the wire; an option decides how each one crosses it.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i32,
    #[livewire(url(as = "q", use = "replace"))]
    pub search: String,
    #[livewire(session(key = "counter-selection"))]
    pub selection: i64,
    #[livewire(locked)]
    pub id: String,
}

#[component]
impl Counter {
    #[livewire(computed)]
    pub fn doubled(&self) -> i32 { self.count * 2 }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/counter)

## Computed

`#[livewire(computed)]` exposes a method to the template like a field. It is memoized for the request and is not dispatchable. `computed(cache, persist, seconds, key, tags)` reads the stored value before the render and writes the value it computed; tags key the entry and `livewire::computed::flush_tags` invalidates every value carrying a tag.

## URL

`#[livewire(url(as = "q", use = "replace"))]` binds the field to the query string; the snapshot records the effect and the browser updates the URL. `use = "push"` adds a history entry.

## Session

`#[livewire(session(key = "..."))]` keeps the field in the session, out of the snapshot. It hydrates before the render and persists when the request ends.

## Locked

`#[livewire(locked)]` refuses a browser update to the field; only the server writes it.

## Reactive

A reactive prop (`#[livewire(reactive)]`) is forwarded by a parent and updated when the parent's value changes.

## Form objects

A form object is a struct that derives `LivewireComponent` and carries no view; the owning field is marked `#[livewire(form)]`. The browser updates `preferences.name`, and the object crosses as one plain JSON object.

A field without an option crosses as plain JSON and is coerced back to its Rust type on hydration. A type that cannot be coerced needs a synthesizer, which is what `ModelRef`, the paginator, and the form object already provide.
