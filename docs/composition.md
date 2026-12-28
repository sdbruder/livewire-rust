# Composition

A component renders other components, passes them HTML, props, and events, and the server keeps each child addressable across updates.

```
<div class="card">
    <h2>Posts</h2>
    <livewire:post-row :post="post" wire:key="post-{{ post.id }}" />
</div>
```

Live example[open ↗](https://live.livewirerust.com/examples/nested)

Bump the parent and watch the child re-render; the parent passes the prop, the child skips while it is unchanged.

A parent's template renders its children as it renders itself. The server mounts each child, records it in the parent's `memo.children`, and injects the child's own `wire:id`, `wire:snapshot`, and `wire:effects` attributes. A later update of the parent does not mount those children again: it emits a stub with the child's ID, so the browser morphs the child in place and the child keeps its state.

## Nesting

Inside a `.livewire` view, write the tag. In a plain `.html` page, call the function the tag compiles to.

```
<div class="card">
    <h2>Posts</h2>
    <livewire:post-row :post="post" wire:key="post-{{ post.id }}" />
</div>
```

```
{{ livewire("counter", {"count": 1}, "counter-1") }}
```

A bound attribute (`:post="post"`) becomes a named mount parameter. A plain attribute becomes a prop when the child declares a field of that name, and is otherwise forwarded as the child's `attributes` helper, which its view prints with `{{ attributes }}`. `wire:key` names the child in the parent's record; `wire:ref`, `lazy`, `defer`, and any `@`-prefixed parameter are reserved by the protocol and never become props.

The parent's snapshot holds one entry per child, keyed by the parent's key for it, with the child's root tag and its instance ID:

```
"memo": {
    "id": "kOa7wQ2cJv9tLbX1mR4d",
    "name": "posts",
    "children": { "post-1": ["div", "n3Pq8sVtY2bKcW7hJ5Lm"] },
    "release": "a-a-a"
}
```

Each child snapshot also records `memo.parent` with the parent's ID and key. A child updated beside a parent that stubbed it must name the same parent and key, and a child map entry with an invalid tag or ID is refused.

On the next render of the parent, each recorded child becomes its stub, and the browser then updates the child with its own request:

```
<div wire:id="n3Pq8sVtY2bKcW7hJ5Lm" wire:name="post-row" wire:key="post-1"></div>
```

A key you write always wins. With `smart_wire_keys` enabled (the default), a nested component without a key receives one derived from the template's identity, its position in the source, and each enclosing `loop.index0`. Set `smart_wire_keys = false` in the `livewire` config section to turn that off; the compiler then passes no key.

A normal render records only the children it met, so a child that a conditional no longer renders leaves `memo.children`. A render that is skipped keeps the previous children, and a child removed by its parent in the same request skips its own render. A direct `{{ livewire(..) }}` call takes its key as the third argument; without one it is keyed by render order, which moves if a conditional sibling disappears.

## Slots

The content of a paired tag is passed to the child as its `slot`. It is rendered by the parent, never stored in the `data` object, and reaches the child's view as safe markup.

```
<livewire:nested-child :step="step">
    <em>from the parent</em>
</livewire:nested-child>
```

```
<div class="card">
    <p>Step: {{ step }}</p>
    <div data-slot>{{ slot }}</div>
</div>
```

The server keeps the slot in `memo.slots` so every later render of the child still has it. When a parent re-renders a child it stubs, the slot does not disappear: the server wraps the content in fragment markers and sends it as an `effects.slotFragments` entry, which the browser morphs inside the child's element.

A fragment is a comment pair, and the browser reads its metadata as `key=value` pairs separated by `|`:

```
<!--[if FRAGMENT:type=slot|name=slot|token=slot|id=n3Pq8sVtY2bKcW7hJ5Lm]><![endif]-->
    <em>from the parent</em>
<!--[if ENDFRAGMENT:type=slot|name=slot|token=slot|id=n3Pq8sVtY2bKcW7hJ5Lm]><![endif]-->
```

This port has no `x-slot` syntax, so only the default slot can be filled from a template.

**Forwarded attributes are placed by the child view.** The server separates a plain attribute from the mount parameters, records it in `memo.attributes`, and exposes it as `{{ attributes }}`. The child view decides where the attributes go; they are not injected into the root automatically. They survive later renders through the memo. There is no `merge` equivalent to upstream's `$attributes->merge(['class' => ...])`; the forwarded set is printed as-is.

## Reactive props and modelable children

A field marked `#[livewire(reactive)]` takes its value from the parent: whatever the parent renders the child with, under that name, is the child's value. The server stores the parameters the parent passed, lists the reactive field names in the child's `memo.props`, and applies the parent's value before the child renders.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.nested-child")]
pub struct NestedChild {
    #[livewire(reactive)]
    pub step: i64,
}
```

An update can then be answered without a render. When the child's props are unchanged from what the parent passed in the same batch, the update carries no property change, and every call is `$commit`, the response for that child is only:

```
{"skip": true, "id": "n3Pq8sVtY2bKcW7hJ5Lm"}
```

A field marked `#[livewire(modelable)]` binds to a parent value. The parent writes `wire:model="name"` on the child tag; the server records `memo.bindings` and `bindingsDirectives`, injects `x-model`/`x-modelable` into the child's root, seeds the field from the parent on mount, and takes a parent value committed in the same batch. Alpine keeps both sides in step between requests.

```
<livewire:modelable-field wire:model="name" wire:key="field" />
```

The demo renders a bound pair live at [/livewire/modelable ↗](https://live.livewirerust.com/livewire/modelable).

## Lazy and deferred components

Mark the component's `#[component]` attribute. The first render is a placeholder: one empty root element carrying `wire:init="__lazyLoad"` and a memo flag that says the component has not loaded.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.deferred")]
pub struct Deferred {
    pub title: String,
}

#[component(lazy)]
impl Deferred {}
```

On mount the server writes `"lazyLoaded": false` into the snapshot and renders `<div></div>`. A configured `component_placeholder` view replaces that empty root, so an application can ship a skeleton; it receives `{{ attributes }}` and the parent's `{{ slot }}`. The browser fires `__lazyLoad`, which is a protocol signal rather than a method: the action allowlist accepts it and returns nothing. Until it arrives, any other update or call on the placeholder answers `419` (the debug page is `500`). The update that follows renders the real view, and the snapshot it returns carries `"lazyLoaded": true`. `defer` takes the same path in this port: both options produce the same placeholder and the same `wire:init` signal. A page component uses the same path: the first response is the placeholder wrapped in the layout, and the update fills in the body. This port runs the component's mount hook before the placeholder renders, so the snapshot already carries its state; upstream defers mount and carries mount params in a signed container.

**The async phase is separate from the placeholder.** The update pipeline resolves model references and cached computed values before the render; the placeholder is what a component or a page shows until its first update arrives. Mount stays synchronous, so a value the first render needs must be passed as a prop or held with `ModelRef::of`, `LazyModel::of`, or `LazyCollection::of`.

A lazy child that receives a slot stores it at mount; a configured placeholder view can print it with `{{ slot }}`, and the real view prints it again when it loads.

## Islands

Islands are supported, with upstream's fragment contract: an island is a region of a component that can be re-rendered alone. Write `@island` around it; the compiler turns the block into the fragment pair that the browser's island code parses.

```
@island(name: 'log')
    <p data-count>{{ count }}</p>
@endisland
```

```
<!--[if FRAGMENT:type=island|name=log|token=1f2e3d4c-0|mode=morph]><![endif]-->
    <p data-count>0</p>
<!--[if ENDFRAGMENT:type=island|name=log|token=1f2e3d4c-0|mode=morph]><![endif]-->
```

The options are `name`, `mode` (`morph`, `append`, or `prepend`), `lazy: true` or `defer: true`, `always: true`, `skip: true`, and `with: {'name': expression}`, whose values become locals in the island. A lazy or deferred island renders its `@placeholder` block first — or an empty element when it has none — and loads through `wire:intersect.once="__lazyLoadIsland"` or `wire:init="__lazyLoadIsland"`; a skipped island waits for an action that targets it. A block with no name uses its token, and two islands always have distinct tokens.

The compiler extracts each island's body. When an action runs inside an island, the browser sends the island's name and mode, and the server renders only those bodies — not the component's template — answering with their fragments in `effects.islandFragments` instead of the whole markup in `effects.html`. The fragments are stamped with the mode the browser asked for, which is how `wire:island.append` and `wire:island.prepend` reach it. Islands sharing a name all update, and a nested island updates without re-rendering its parent.

An action can send an island before it finishes: `self.stream_island(context, "feed", "morph")` renders the island from the current state and writes it as a stream frame, which the browser applies at once.

A full component update renders an island only when it is `always`; the others answer with a skip marker, and the browser keeps their DOM. `__lazyLoadIsland` renders the extracted island, so the component's other markup and islands do not run. If the targeted island cannot be found, the response falls back to the full markup.

A `@placeholder` may sit anywhere in an island, including inside a conditional: on a lazy, deferred, or skipped island the placeholder render stops at the first reached `@endplaceholder` as upstream does, and the normal body skips the placeholder block. An unclosed placeholder stops the render with a clear error. Every island body renders on its own with the component's data, so a variable declared outside the island in the component template is not visible inside it, as upstream requires. The snapshot lists every island in source order as `memo.islands`.

```
@island(name: 'details', lazy: true)
    {% if show_details %}
        @placeholder
            <div data-placeholder>Loading… {{ count }}</div>
        @endplaceholder
    {% endif %}
    <div>Details for {{ count }}</div>
@endisland
```

The placeholder render takes the component's data and stops at the first reached `@endplaceholder`; a placeholder inside a false branch is skipped and the rest of the island renders. The snapshot records every island and its token in source order:

```
{
  "memo": {
    "islands": [
      {"name": "log", "token": "1f2e3d4c-0"},
      {"name": "details", "token": "1f2e3d4c-1"}
    ]
  }
}
```

Live example[open ↗](https://live.livewirerust.com/livewire/ticker)

## Teleport and persist

Both directives compile to Alpine attributes; the browser runtime does the work.

```
@teleport('#modal')
    <div class="dialog">Saved.</div>
@endteleport

@persist('player')
    <div id="player">...</div>
@endpersist
```

The first becomes `<template x-teleport="#modal">...</template>`, the second `<div x-persist="player">...</div>`, because Alpine requires a wrapper element there. Neither is a server feature, so neither survives if Alpine is not on the page.

## Scripts and assets

A `@script` block is captured while the view renders and sent as `effects.scripts`, keyed by component name and template position. The browser runs it once per component instance, so two counters run the block twice; `memo.scripts` accumulates the keys and a later render does not resend a block the browser already ran.

```
@script
    <script>
        window.__counterScripts = (window.__counterScripts || 0) + 1;
    </script>
@endscript
```

Two counter instances each carry the block in their effects, and their snapshots carry `"scripts": ["counter:script:0"]`. An `@assets` block is captured into the response-level `assets` object instead: it is injected into the head once per page, before the Livewire styles on a page load, and by the client on an update. `memo.assets` records its keys, and a key the snapshot already carries is never sent again.

## Single-file components and modules

A component names its view with `#[livewire(view = "livewire.counter")]`, which loads `resources/views/livewire/counter.livewire`, or carries the markup itself:

```
#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>{{ count }}</div>")]
pub struct Counter {
    pub count: i32,
}
```

A JavaScript or CSS file beside the component is served by the module routes, at a path built from the component name. The name is encoded because `.` and `:` are legal in a component name and not in a path segment: `.` becomes `--`, `::` becomes `---`, and `:` becomes `----`. So `pages::counter` is served at `/livewire-1a2b3c4d/js/pages---counter.js`. The files are read from `view_path` and `component_path`, a name that would leave those directories answers 404, and so does a component with no such file.

A mounted component announces the modules it has: `scriptModule` makes the client import the file and run its `run` export with the component proxy as `this`; `styleModule` loads the scoped stylesheet, which the route wraps in `[wire:name="component"] { … }` using CSS nesting; `globalStyleModule` loads the unscoped one. A child mounted by an update cannot put effects in its parent's snapshot, so the updating root component names it in `childScriptModules` before the morph, and the client starts the import early.

Move a component between the two forms with the console command:

```
cargo run -- livewire:convert counter
```

Converting a single-file component writes the sibling `.livewire` view and rewrites the attribute to `#[livewire(view = "livewire.counter")]`. Converting the other way inlines the view and leaves the file behind; add `--remove-view` to delete it. The command rewrites the module it reads, so it needs no `--force`.

## What is not here

| Feature | State |
| --- | --- |
| Named slots, `x-slot` | Absent; only the default `slot` |
| Automatic file, form, and paginator tags | The tagged wrappers exist, but those existing shapes still cross as plain JSON |
