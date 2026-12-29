# Models, pagination, and computed properties

A row never crosses the wire: the snapshot carries a key, and the server fetches the row before it renders. Pagination and computed values follow the same rule: the browser holds a reference, the server recomputes.

```
use livewire::LivewireComponent;
use livewire::component;
use livewire::models::ModelRef;

use crate::models::Post;

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-card")]
pub struct PostCard {
    #[livewire(model)]
    pub post: ModelRef<Post>,
}

#[component]
impl PostCard {
    pub fn load(&mut self, id: i64) {
        self.post = ModelRef::referencing(id);
    }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/post-card)

The snapshot holds the row key, never the row; load another post and the server fetches it before rendering.

## What crosses the wire

Most fields are plain JSON. A field whose JSON form cannot be read back without a type tag goes through a synthesizer: its value sits in `data` under the field's name, and its metadata sits in `data.__meta__` under the same name. The metadata's `s` key names the synthesizer.

The runtime synthesizer table always holds five keys: `arr`, `std`, `str`, `int`, and `float`. An application adds its own with `registry.register_synth::<S>()` or `register_synth_key`. The registry rejects a second registration under the same key.

**Metadata comes from the server, never from the update.** The key is read from the checksum-protected snapshot, or from the fields a form object held on the server before the update; a browser cannot choose it through a form object update or a dotted path into `__meta__`. The synthesizer is the one the derive named for the field's Rust type, and no type is ever instantiated from a name in the input.

## Model references

The `models` module sits behind the crate's `database` feature, together with the framework's database dependency. Enable one driver beside it, for example `database-sqlite`.

```
use livewire::LivewireComponent;
use livewire::component;
use livewire::models::ModelRef;

use crate::models::Post;

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-card")]
pub struct PostCard {
    #[livewire(model)]
    pub post: ModelRef<Post>,
}

#[component]
impl PostCard {
    pub fn load(&mut self, id: i64) {
        self.post = ModelRef::referencing(id);
    }
}
```

`#[livewire(model)]` takes a `ModelRef<T>`, `Option<ModelRef<T>>`, `Vec<ModelRef<T>>`, `LazyModel<T>`, or `LazyCollection<T>` field; with `legacy_model_binding`, a direct `Post` or `Vec<Post>` is also accepted. The derive rejects any other type, and rejects combining it with `synth`, `session`, or `skip`. The model type comes from the field, so the class name in a snapshot is always the field's own type, never a name the input chose.

`ModelRef<T>` keeps a key and an optional row:

| Method | Meaning |
| --- | --- |
| `ModelRef::referencing(key)` | A reference whose row is fetched on the next update |
| `ModelRef::of(row)` | A reference to a row the caller already holds |
| `get()` | The row, when it has been fetched |
| `unresolved()` | The key still to fetch, or `None` when the row is held |
| `key()` | The key, fetched or not |
| `ModelRef::<T>::class()` | The model's morph name, which the wire metadata carries |
| `found(Option<T>)` | Takes the fetched row, or fails with `ModelNotFound` |

## Optional and list references

A `model` field may also declare `Option>` or `Vec>`. An absent relation crosses as `null` with the same class, a list crosses as its keys, and the pipeline fetches every unresolved key before the render.

```
#[livewire(model)]
pub maybe: Option<ModelRef<Post>>,
#[livewire(model)]
pub many: Vec<ModelRef<Post>>,
```

The demo application renders both shapes live at [/livewire/model-shapes ↗](https://live.livewirerust.com/livewire/model-shapes).

## Direct legacy fields

With `legacy_model_binding`, a field may also be a direct `Post` or `Vec<Post>`. A default row — its key is zero, an empty string, or a nil UUID/ULID — crosses without a key and hydrates as the model's `Default`, so the first update does not query a row that cannot exist. A real row crosses by key and is fetched before the synchronous hook. The model must implement `Default`. An `Option<Post>` holding a default row crosses as `null` and hydrates as `None`, because the optional shape does not require the model to implement `Default`.

## The wire form of a reference

The key is the field's value, and the metadata rides beside it in `data.__meta__`. The row is not sent.

```
"data": {
  "post": 12,
  "__meta__": {
    "post": { "s": "mdl", "class": "post" }
  }
}
```

An empty reference crosses as `null`. Hydration checks the class against the field's type; a reference to another class is a hydration failure (`419`).

## When the row is fetched

Fetching is part of the update pipeline, not of hydration. `ModelRef` only writes and reads the reference; the derive generates the async fetch for each model field, and the pipeline calls it twice. A `Vec<ModelRef<T>>` fetches all unresolved keys with one `find_many` query and keeps the list's order.

1. After the snapshot hydrates the fields and the `hydrate` lifecycle runs, before `updating`, `updated`, and any action.
2. After the actions run, before the render, for references still unresolved. An action or a `$set`-style update that writes a new key is fetched before that same response renders.

Mount does not fetch. `mount` is synchronous, and the row is resolved in the next update. A reference passed to the mount is therefore resolved on the first update, not on the first render.

A key that names no row is a `404`: `Unable to find the [post] model for the reference [9999999].` The reference keeps the key it asked for, so the message can name it.

## What is not there

- **Lazy references, not PHP proxies.** `LazyModel<T>` and `LazyCollection<T>` cross as keys and resolve in the two pipeline passes above, one `find_many` for a collection. There is no object that proxies a row before it is fetched.
- **No `mdl` entry in the runtime table.** The derive names `ModelRef<T>` itself, so nothing resolves a model type from input. `registry.has_synth("mdl")` is false.

## Pagination

Paging uses the framework's paginator. A component keeps the page number, the last page, and the rows it needs; the paginator itself lives for one request:

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-list")]
pub struct PostList {
    #[livewire(url(as = "page", use = "push", always_show = true))]
    pub page: i64,
    #[livewire(synth(livewire::synthesizers::Paginator<Row>))]
    pub paginator: Paginator<Row>,
}

#[component(paginate)]
impl PostList {
    async fn load(&mut self) -> laravel::Result<()> {
        let page = Post::query()
            .order_by(Post::id.desc())
            .paginate(PER_PAGE)
            .page(self.page as u64)
            .await?;

        self.paginator = Paginator {
            items: page.items().iter().map(Row::from).collect(),
            last_page: page.last_page() as i64,
        };
        Ok(())
    }
}
```

The page number is a query-string field, so its URL descriptor is sent at mount and the browser keeps `?page=` in the address as it changes. The rows and the last page live in `Paginator<Row>`, which crosses as a `pgn`-tagged field; the template reads `paginator.items` and `paginator.last_page`. The initial page comes from the page that mounts the component: the route handler awaits the first paginator and passes the wrapper and `page` as props.

A page past the end is clamped, not empty. `go(99)` on a two-page list answers with page `2`.

A component opts in with `#[component(paginate)]` and implements `WithPagination`: `page()`, `last_page()`, `set_page()`, and an async `load_page()` that fetches the rows. The macro then publishes `nextPage`, `previousPage`, `gotoPage(page)`, and `resetPage` from the trait, with the same clamping. The `pagination_theme` setting exists but the port ships no paginator views; write the controls in the component's template (`wire:click="nextPage"`).

## Computed properties

Mark a method with `#[livewire(computed)]`. The template reads it like a field, and it is never stored on the wire:

```
/// Twice the count, computed for the template rather than stored on the wire.
#[livewire(computed)]
pub fn doubled(&self) -> i32 {
    self.count * 2
}
```

```
<p>Doubled: <strong>{{ doubled }}</strong></p>
```

The value is memoized for the rest of the request, keyed by component ID and property name, so a template that prints it twice computes it once. It is added to the render data only; `data` in the snapshot carries fields, not computed values, and the next request computes it again.

A computed method takes `&self`, no arguments, and is not an action. A call naming it is an unknown method (`419`).

**Caching and persistence.** `#[livewire(computed(cache, seconds = 30))]` stores the value under `lw_computed.{component}.{method}` for `seconds` (default 3600). `computed(persist)` stores it under `lw_computed.{id}.{method}`, so it follows the component instance. An explicit `key` overrides both. The value is read before the render and written after it, only when the render actually computed it; a cache hit keeps its original lifetime. `tags(..)` adds cache tags: the key includes each tag's current generation, and `livewire::computed::flush_tags(["posts"])` makes every value carrying that tag miss and recompute on its next read. Laravel tags through its cache store; Laravel for Rust's cache has no tags, so the generation lives in the cache as `lw_computed_tag.{tag}`.

A tagged value and its flush action look like this:

```
// Cache the value under two tags; the key carries both generations.
#[livewire(computed(cache, seconds = 30, tags("posts", "users")))]
pub fn cached_total(&self) -> String {
    expensive_total()
}

// Invalidate every computed value carrying `posts`; untagged values stay.
pub async fn clear_posts(&mut self) -> Result<(), livewire::LivewireError> {
    livewire::computed::flush_tags(["posts"]).await.map_err(|error| {
        livewire::LivewireError::Database { message: error.to_string() }
    })
}
```

Live example[open ↗](https://live.livewirerust.com/livewire/computed-tags)

## What is deferred

The update pipeline has an async phase after the actions and before the render: `resolve_state` reads cached computed values, and `hydrate_models` resolves `ModelRef`, `LazyModel`, and `LazyCollection` fields. The mount and the render stay synchronous, so a value a component needs on its first render must be passed as a prop or held with `of(..)`. `#[component(lazy)]` and `#[component(defer)]` add the placeholder path, and a page component uses the same path for its document.
