# Downloads

An action can answer with a file instead of markup.

```
pub fn export(&mut self, context: &mut ComponentContext) {
    context.download(
        "counter.csv",
        format!("count,{}\n", self.count),
        "text/csv",
    );
}
```

Live example[open ↗](https://live.livewirerust.com/examples/effects)

## The effect

`context.download(name, content, content_type)` stores the file in the component's state and adds a `download` effect with the name, the content type, and the content base64-encoded. The render is skipped.

## What the browser receives

The update response carries `effects.download = {name, content, contentType}`; the runtime saves the decoded file. The snapshot still carries the state, so the next request continues from it.
