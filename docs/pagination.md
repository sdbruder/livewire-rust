# Pagination

`paginate` publishes the page actions; the view renders the links.

```
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-list")]
pub struct PostList {
    pub page: u64,
}

#[component(paginate)]
impl PostList {}
```

Live example[open ↗](https://live.livewirerust.com/livewire/post-list)

## The option

`#[component(paginate)]` publishes `nextPage`, `previousPage`, `gotoPage`, and `resetPage`. The component keeps the current page in a wire field, so the snapshot round-trips it.

## The view

The view renders the links with `wire:click="previousPage"` and `wire:click="nextPage"`, and prints the rows the component resolved. The demo's `post-list` is the example.
