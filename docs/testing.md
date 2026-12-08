# Testing

`Testable` mounts a component in-process and drives it without HTTP.

```
use livewire::testing::Testable;

#[laravel::test]
async fn the_counter_increments() {
    let mut test = Testable::mount(registry(), "counter", Params::default())
        .expect("mounts");
    test.call("increment", Params::default()).await.expect("runs");
    test.assert_set("count", serde_json::json!(1));
    test.assert_see("Count:");
}
```

## The harness

`Testable::mount(registry, name, params)` renders once; `set(path, value)` updates a field and renders; `call(method, params)` runs an action and applies its effects; `html()`, `effects()`, and `returns()` read the result.

## Assertions

`assert_see`, `assert_dont_see`, `assert_set`, `assert_dispatched`, and `assert_redirected` cover the common checks. Each mount and update starts from a fresh request, so a computed value recomputes after a `set`.

## What it does not create

The harness creates no HTTP request, so session- and auth-backed fields hydrate to their defaults. Use the framework's HTTP tests with real cookies for those.
