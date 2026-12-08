# Events & lifecycle

Actions dispatch events and listen to them; hooks run before and after the work.

```
#[component]
impl Counter {
    #[livewire(on = "counter-reset")]
    pub fn reset_from_event(&mut self) { self.count = 0; }

    pub fn announce(&mut self, context: &mut ComponentContext) {
        context.dispatch("counter-reset", ());
    }
}
```

Live example[open ↗](https://live.livewirerust.com/examples/effects)

## Listeners

`#[livewire(on = "name")]` runs the method when the event arrives; `on = "name", method = "other"` runs another method. The event's parameters are the method's parameters.

## Dispatch

`context.dispatch("name", params)` adds a `dispatches` effect; the client delivers it after the response. `dispatchSelf`, `dispatchTo`, and `dispatchToChildren` target one component.

## Lifecycle hooks

`mount`, `boot`, `initialize`, `hydrate`, `dehydrate`, `destroy`, `updating`, `updated`, `rendering`, and `rendered` are methods on the impl; the macro calls them in the upstream order. A hook that returns `Result` stops the request when it fails.
