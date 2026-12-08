# Recipes

The patterns a real screen needs, with the code beside a running example. Every example is a component in the demo application and answers on [live.livewirerust.com](https://live.livewirerust.com/).

Each example is a Rust struct plus a Jinja view. Actions are async where the work is async — a database query, a stream, a job — and the framework awaits the body before it renders, so the template never reads half-finished state.

## A searchable, sortable, paginated table

The admin-list pattern: the filter, the order, and the page live in the URL, the first render loads through `wire:init`, and every change runs the same async query. The component keeps rows, not models, so the snapshot stays small.

```
use laravel::Result;
use livewire::synthesizers::Paginator;
use livewire::{LivewireComponent, WithPagination};
use serde::{Deserialize, Serialize};

use crate::models::Post;

const PER_PAGE: u64 = 4;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Row {
    pub id: i64,
    pub title: String,
}

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.task-board")]
pub struct TaskBoard {
    #[livewire(url)]
    pub search: String,
    #[livewire(url)]
    pub sort: String,
    #[livewire(url(as = "page", use = "push", always_show = true))]
    pub page: i64,
    #[livewire(synth(livewire::synthesizers::Paginator<Row>))]
    pub paginator: Paginator<Row>,
}

#[component(paginate)]
impl TaskBoard {
    pub fn mount(&mut self) {
        if self.sort.is_empty() {
            self.sort = "newest".to_owned();
        }
        self.page = self.page.max(1);
        self.paginator.last_page = self.paginator.last_page.max(1);
    }

    /// Runs through `wire:init` and after every filter or order change.
    pub async fn reload(&mut self) -> livewire::component::Result<()> {
        self.page = 1;
        self.load()
            .await
            .map_err(|error| livewire::error::LivewireError::Database {
                message: error.to_string(),
            })
    }

    async fn load(&mut self) -> Result<()> {
        let mut query = Post::query();
        let term = self.search.trim();
        if !term.is_empty() {
            query = query.filter(Post::title.like(format!("%{term}%")));
        }

        let query = match self.sort.as_str() {
            "oldest" => query.order_by(Post::id.asc()),
            "title" => query.order_by(Post::title.asc()),
            _ => query.order_by(Post::id.desc()),
        };

        let paginator = query.paginate(PER_PAGE).page(self.page as u64).await?;
        self.paginator = Paginator {
            items: paginator.items().iter().map(|post| Row {
                id: post.id,
                title: post.title.clone(),
            }).collect(),
            last_page: paginator.last_page() as i64,
        };
        Ok(())
    }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/task-board)

The view is a plain Jinja template. `wire:model.live.debounce.300ms` sends the filter as the user types, `wire:change` runs the async action, and the paginator's own actions move the page.

```
<div class="card" wire:init="reload">
    <label>Search
        <input type="search" wire:model.live.debounce.300ms="search" wire:change="reload">
    </label>
    <label>Sort
        <select wire:model.live="sort" wire:change="reload">
            <option value="newest">Newest</option>
            <option value="oldest">Oldest</option>
            <option value="title">Title</option>
        </select>
    </label>

    <ul>
        {% for post in paginator.items %}
            <li data-row="{{ post.id }}">{{ post.title }}</li>
        {% endfor %}
    </ul>

    <button type="button" wire:click="previousPage">Previous</button>
    <span>{{ page }} / {{ paginator.last_page }}</span>
    <button type="button" wire:click="nextPage">Next</button>
</div>
```

Why it holds up: the state is in the URL, so a reload keeps the view; the query is async and awaited before the render; the rows are a separate type, so no model crosses the wire; and `reload` resets the page, so a narrower filter never lands on an empty page 3.

## A form with validation

The form object crosses the wire as one JSON object, so the browser updates `preferences.name` by path. Validation runs on the action that needs it, and the errors come back in the same response.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.profile")]
pub struct Profile {
    #[livewire(form)]
    pub preferences: Preferences,
}

#[component]
impl Profile {
    pub fn reject(&mut self, context: &mut ComponentContext) {
        context.validate([("preferences.name", Rule::required())]);
    }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/profile)

Rules run where the data is used, never on every keystroke: a `wire:model.live` update stays cheap, and the action that commits validates and answers with `error("preferences.name")` in the view.

## A streaming answer

An action that streams sends frames while it runs, so a slow answer appears piece by piece instead of after a pause. The body stays async and the final render closes the stream.

```
pub async fn run(&mut self, context: &mut ComponentContext) {
    for step in ["Fetching…", "Parsing…", "Summarising…"] {
        context.stream(step);
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    }
    self.done = true;
}
```

Live example[open ↗](https://live.livewirerust.com/examples/streamer)

Streaming is for progress, not for partial state: the component's fields change in the same request, and the browser receives the final snapshot with the last frame.

## A file upload

Uploads go straight to a temporary disk, the field holds the reference, and the action moves or stores it. The same field validates size and type before the move.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    #[livewire(upload)]
    pub file: Option<UploadedFile>,
}
```

Live example[open ↗](https://live.livewirerust.com/examples/upload)

The upload endpoint is separate from the update endpoint, and a finished upload only sends the reference, so a large file never travels in a component snapshot.

## A deferred first render

`#[component(defer)]` renders a placeholder first and loads the real body after the page paints. The update that fills it is the same one a lazy component uses.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.deferred")]
pub struct Deferred {
    #[livewire(skip)]
    pub title: String,
}
```

Live example[open ↗](https://live.livewirerust.com/examples/deferred)

Deferring is for content below the fold or behind a slow query: the first byte is the page, and the component fills itself in without blocking it.

## A model reference

A field marked `#[livewire(model)]` crosses as the model's class and key; the pipeline fetches the row before the hooks and the render read it.

```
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

The class comes from the Rust type, never from the request, so a forged snapshot cannot name a type to instantiate. A missing row answers with the upstream error instead of rendering an empty card.

## A composed component

A parent renders a child with `{{ livewire(..) }}`; the child's updates travel on their own and the parent re-renders only when it must.

```
<div class="card">
    <h2>Parent</h2>
    <p>Count: {{ count }}</p>
    {{ livewire("nested-child", {"count": count}, "nested-child") }}
</div>
```

Live example[open ↗](https://live.livewirerust.com/examples/nested)

A child is a component, not a template include: it has its own snapshot, its own actions, and its own render. The parent passes props and reads nothing back unless it listens.

## A modal outside the tree

`wire:teleport` moves markup to the body, so a dialog escapes an ancestor's overflow or stacking context while its state stays in the component.

```
<div class="card">
    <button type="button" wire:click="$set('open', true)">Open</button>
    <div wire:teleport="body">
        <dialog {% if open %}open{% endif %}>…</dialog>
    </div>
</div>
```

Live example[open ↗](https://live.livewirerust.com/examples/teleport)

The teleport target is a selector, not a new component: the dialog keeps its parent's state and events, and the browser's own dialog handles focus and the backdrop.

## A tested component

The crate ships an in-process harness. A test mounts the component with the real protocol, calls actions, and asserts the state and the markup, without a server or a browser.

```
#[test]
fn the_counter_adds_the_value_the_button_sends() {
    let mut test = Testable::new(Counter::default());
    test.mount();
    test.call("increment", json!({"by": 3}));
    assert_eq!(test.instance().count, 3);
    assert!(test.html().contains("data-count=\"3\""));
}
```

Drive the same surface the browser drives: the mount, the property updates, and the actions. Assertions on the rendered markup catch the view, and assertions on the instance catch the state, so a passing test means both agree.

## The async checklist

- **Await in the action, not in the template.** A query, a job, a stream: the body is `async fn`, and the framework waits before the render.
- **Validate where the data is used.** A live update stays cheap; the committing action validates and returns the errors in the same response.
- **Keep the URL state.** A filter, an order, a page: `#[livewire(url)]` makes the view reloadable and shareable.
- **Send references, not rows.** `ModelRef` crosses as class and key; a list keeps row structs, so the snapshot stays small.
- **Reset on a narrower query.** A filter change goes back to page one, so the response is never an empty page.
- **Test the protocol surface.** The `Testable` harness mounts, updates, and calls actions in-process.
- **Authorize the action.** A policy path or a registered gate refuses before the body runs; the browser sees `403`, never a partially applied change.

The examples run on [live.livewirerust.com](https://live.livewirerust.com/); the source of each is in the demo application under `src/livewire/` and `resources/views/livewire/`.
