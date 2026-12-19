# SPA navigation

`wire:navigate` swaps the body of a page without a reload. The client is upstream; the server answers an ordinary page GET.

```
<a href="page-deferred" wire:navigate>Open the deferred page</a>
<a href="/livewire/lab" wire:navigate.hover>Feature lab</a>

@persist('player')
  <audio src="/episode.mp3" controls></audio>
@endpersist
```

Live example[open ↗](https://live.livewirerust.com/livewire/page-demo)

## Variants

`wire:navigate`, `wire:navigate.hover` (prefetch on hover), and `wire:navigate.preserve-scroll` are all client-side. The target must be a full document from the crate's page path. A response whose content type is not `text/html`, or a redirect to another origin, is handed to the browser rather than swapped into the document.

## Events

The client fires `livewire:navigating`, `livewire:navigated`, and `livewire:navigate`; listen with `document.addEventListener` or Alpine's `x-on`.

## Persist and assets

`@persist('name') ... @endpersist` compiles to `x-persist`, so the element survives the swap. `@assets` and `@script` add head assets and scripts that the client merges after the visit.

## Redirecting

`context.add_effect("redirect", url)` is a normal redirect; `context.add_effect("redirectUsingNavigate", url)` makes the client navigate instead. The update path recognises both and skips the render. A redirect during mount on a page request answers with an HTTP `302`.

The target route must return a full document (a page component or a layout with `livewire:scripts`). A partial fragment is not a navigation target.
