# Model synths and the async resolve pass

A component field that holds a model should cross the wire as a **reference** (class and key), not as
the row, and the row must be fetched again before the component renders or acts. Upstream does this
synchronously because Eloquent is synchronous. Laravel for Rust is not, so this port needs an async
pass between hydration and render.

This document fixes that design before any code is written.

## What the framework offers

Read from `laravel-rust-database`, at the version the crate pins:

| Item | Use |
| --- | --- |
| `Model::META: Meta<Self>` | `morph` is the class name for the wire (default: the struct name in snake case, `#[model(morph = "..")]` overrides it); `key` is the key column; `route_key` is what route binding uses |
| `Model::Key: ModelKey` | `Clone + Eq + Display + Serialize + DeserializeOwned`, so a key crosses the wire as JSON |
| `ModelQuery::find(key)` | `impl Future<Output = Result<Option<M>>>`; a key is its own comparable, since `impl<T: IntoExpr + Clone + Decode> ComparableTo<T> for T` and `ModelKey` requires both |
| `Post::query()` | an **inherent** method the `#[model]` macro generates in the model's own crate |
| `query_of(&model)` | a generic builder, but it needs an instance, which an unresolved reference does not have |

The last two lines decide the central question: there is no public generic `ModelQuery` constructor
to call from a library crate, but there is one from the crate that declares the model. **The derive
generates the fetch**, because generated code is expanded in the consumer's name space, where
`Post::query()` resolves.

## Decisions

### 1. The field declares the model, and the derive emits the fetch

```rust
#[livewire(model)]
pub post: ModelRef<Post>,
```

The derive reads the model type from the field's type (`ModelRef<Post>` → `Post`) and emits, into the
component's own crate:

```rust
if let Some(key) = self.post.unresolved() {
    let found = Post::query().find(key).await.map_err(/* 500 */)?;
    self.post.found(found).map_err(/* 404 when None */)?;
}
```

Rejected alternatives:

- **A loader trait** (`trait Loadable { async fn find(..) }`) implemented per model. It works, but it
  makes every user write boilerplate the macro already knows how to write.
- **An async `Synth`.** The `Synth` trait is synchronous by design: hydration must not do I/O, or
  every field would await. Resolution belongs to the request pipeline, not to a field.

### 2. A trait hook, not a special case in `render`

`Component` gains one method with a default:

```rust
async fn hydrate_models(&mut self, context: &mut ComponentContext) -> Result<()> {
    Ok(())
}
```

The derive implements it for any struct that has `#[livewire(model)]` fields (`Ok(())` otherwise, so
every component keeps working). `render::update` calls it once.

### 3. Where in the pipeline

```
decode snapshot → verify checksum → hydrate_fields → hydrate_models (await)
                → reactive props → updating/updated hooks → calls
                → hydrate_models again (unresolved refs only) → render → dehydrate
```

Before `updating`/`updated` and before actions, because both may read the model; before render,
because a template writes `{{ post.title }}` and MiniJinja is synchronous. The second pass exists
because an action or `$set` can write a new key after the first one ran; it is idempotent — only
references that are still unresolved fetch.

`mount` does **not** resolve: mount props are plain values, and a `ModelRef` field starts empty
(`ModelRef::default()`). A page that wants a model in a component passes
`ModelRef::referencing(key)` as the prop. This keeps the synchronous mount honest instead of
pretending to await inside it.

### 4. The wire shape

The existing synth envelope: the key in `data`, the metadata in `__meta__`.

```json
"data": { "post": 12, "__meta__": { "post": { "s": "mdl", "class": "post" } } }
```

`__meta__` sits inside `data`, beside the synthesized fields, which is where every synthesizer's
metadata already lives in this port.

Upstream writes `[null, {"s": "mdl", "class": …, "key": …}]` because PHP and Rust never share a
snapshot (a stated non-goal of the port), so the shape is ours; the readable form is worth more than
byte-parity with an unread format.

Dehydrate (synchronous) writes `T::META.morph` and the key. Hydrate rebuilds an unresolved
`ModelRef` and **verifies the class against the field's type**: a mismatch is `HydrationFailed`
(419). The field's Rust type is the allowlist, which is stronger than upstream's runtime registry:
an unknown class cannot even name a type to instantiate.

### 5. The three model shapes

A `#[livewire(model)]` field may declare `ModelRef<T>`, `Option<ModelRef<T>>`, or
`Vec<ModelRef<T>>`. An absent optional relation crosses as `null` with the model's class; a list
crosses as its keys. The macro refuses any other shape rather than silently hydrating to the wrong
thing.

### 6. The hook's name

`hydrate_models`, not `hydrate`: `hydrate` is a lifecycle method a component may write itself, and
shadowing it would make the resolution invisible or run twice.

### 7. A browser update writes the key, not the row

`{"updates": {"post": 13}}` and `$set('post', 13)` both reach `set_field`, and the derive emits the
arm for every model field:

```rust
"post" => {
    let key: <Post as Model>::Key = decode(value).map_err(/* 419 */)?;
    self.post = ModelRef::referencing(key);
}
```

The class is not read from the request: it comes from `T::META.morph` at compile time. The reference
starts unresolved, and the second `hydrate_models` pass fetches it before the same response renders,
so a key written by `$set` shows its row immediately instead of a blank element.

The default serde arm cannot do this — it would try to decode a `ModelRef<T>` from a bare key — so
the arm is generated, not inherited.

### 8. Dehydrate always has a key

`Model::META.key.get(&row)` returns `&M::Key`, not an option, so a reference that holds a row always
has a key to write: `data.post = key`. There is no "unsaved model" state to refuse at dehydrate, and
`LivewireState::dehydrate_fields` stays non-fallible for that reason.

A row whose key names nothing — a default-constructed model, or a row deleted before the next
request — answers `404 ModelNotFound` when the reference is resolved, rather than being written as a
null reference the browser would lose. `ModelRef::found(Some(row))` reads the key from the row, so a
created row dehydrates as its real key.

### 9. `ModelRef<T>`

```rust
pub struct ModelRef<T: Model> {
    class: &'static str,        // T::META.morph
    key: Option<T::Key>,
    value: Option<T>,
}

impl<T: Model> ModelRef<T> {
    pub fn referencing(key: T::Key) -> Self;   // for a page's prop
    pub fn get(&self) -> Option<&T>;           // the template and actions read this
    pub fn unresolved(&self) -> Option<&T::Key>;
    pub fn found(&mut self, row: Option<T>) -> Result<()>;  // None → ModelNotFound
}
```

`Default` is an empty reference (`None`/`None`), so `#[derive(Default)]` keeps working.

## Errors

| Case | Variant | Status |
| --- | --- | --- |
| Incoming class ≠ the field's model | `HydrationFailed` (existing) | 419 |
| Key names no row | `ModelNotFound { class, key }` (new) | 404, as route binding answers |
| The query itself fails | `Database { message }` (new, from the framework error) | 500 |

## Deviations, stated

- No PHP ↔ Rust snapshot exchange, so the array envelope is not reproduced.
- A list of references batches with one `find_many`, and `LazyModel<T>`/`LazyCollection<T>` defer their fetch to the same async pass.
- `Model::route_key` is not used: a synth fetches by the primary key, as upstream's `mdl` synth does.

## Tests

| Test | Proves |
| --- | --- |
| crate: `ModelRef` dehydrate/hydrate | key and `class` land in the envelope; a mismatched class is a 419 |
| crate: `ModelRef::found(None)` | a missing row is a 404 with the class and key in the message |
| app: a component with `#[livewire(model)] post: ModelRef<Post>` | an update carrying the reference renders `{{ post.title }}` from a row fetched in the request |
| app: the row deleted between requests | the update answers 404 |
| app: the reference's class edited by hand in the snapshot | the checksum already rejects it; the class check covers a forged reference inside a valid snapshot |

## Phases

1. `ModelRef<T>`, the two error variants, the trait hook, the field option, the derive's fetch, the
   app demo. This is the shippable slice.
2. `CollectionRef<T>`: `where_in` batching, order preserved, one query per class.
3. Morph aliases across relations, and reuse of a model the route already bound.

## Open questions

- Whether `#[livewire(model)]` should also accept `load = "path::to::fn"` for models whose
  `query()` needs a scope (tenancy, soft deletes). Not needed for the first slice; the derive's
  emitted call is the only place to change.
- Whether `hydrate_models` should receive the registry, for a per-application loader. Deferred until
  a scope is actually needed.
