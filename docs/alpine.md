# Alpine

The vendored runtime ships Alpine; `$wire` is the component and `xjs` runs JavaScript sent by the server.

```
<div x-data="{ open: false }">
  <button x-on:click="open = true" wire:click="increment">+</button>
  <p x-show="open">Count: <span x-text="$wire.count"></span></p>
</div>
```

Live example[open ↗](https://live.livewirerust.com/examples/counter)

## $wire

`$wire` is the component's proxy: read a field with `$wire.count`, call an action with `$wire.increment()`, and listen with `$wire.$on('event', ...)`.

## xjs

`context.add_effect("xjs", "…")` sends JavaScript the client evaluates after the response, so a server action can run Alpine code without a custom event.

## wire:ignore

`wire:ignore` keeps the client's DOM in place across a morph, which is how a third-party widget or an Alpine-managed subtree survives an update.
