# Loading & redirects

The client's loading, dirty, and offline directives work with the crate's effects.

```
<button wire:click="increment">+</button>

<span wire:loading wire:target="increment">Saving…</span>
<span wire:dirty wire:target="count">Unsaved changes</span>
<span wire:offline>Offline</span>
```

Live example[open ↗](https://live.livewirerust.com/examples/counter)

## Loading

`wire:loading` shows an element while a request runs; `wire:target="action"` narrows it to one action. The delays `.delay`, `.delay.short`, and `.delay.long` avoid a flash.

## Dirty

`wire:dirty` shows while a field differs from the server's value. `wire:target="count"` narrows it to that field.

## Offline

`wire:offline` shows while the browser reports no network; the runtime retries the next action when it returns.

## Redirects

`context.add_effect("redirect", url)` during an update answers with a redirect effect; the client follows it. `redirectUsingNavigate` navigates instead, and both skip the render unless `render_on_redirect` is enabled.

During a mount on a page request the same call answers with HTTP `302` and a `Location` header, and the view does not render. The `X-Livewire` header does not turn that response into an effect: only the update endpoint answers with effects.
