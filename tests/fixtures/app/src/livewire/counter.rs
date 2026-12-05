//! A counter that exercises the authoring model: a typed `wire:model` field, locked state, actions
//! with parameters, a browser event, a JavaScript evaluation, and a redirect.

use livewire::component::ComponentContext;
use livewire::{LivewireComponent, component};
use serde_json::json;

/// The policy that refuses [`Counter::secret`], and allows nothing else it is not asked about.
pub async fn deny(_counter: &mut Counter) -> Result<bool, String> {
    Ok(false)
}

/// A policy that fails, which is a server fault and not a refusal.
pub async fn explode(_counter: &mut Counter) -> Result<bool, String> {
    Err("the policy store is unreachable".to_owned())
}

/// A counter whose state crosses the wire, except for what it locks.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    /// The number the page shows, and the browser changes only through the actions.
    pub count: i32,
    /// The amount each button press adds or removes, which `wire:model` binds.
    pub step: i32,
    /// A label the browser may edit, which the component validates.
    #[livewire(validate(required, max_length(10)))]
    pub label: String,
    /// The search term the page's query string carries, which the browser may also edit.
    #[livewire(url(as = "q", use = "replace"))]
    pub search: String,
    /// The page the browser is on, which stays in the URL even at its default and keeps the
    /// `keep` key that other parts of the page own.
    #[livewire(url(as = "page", use = "push", always_show = true, except = "keep"))]
    pub page: i64,
    /// A choice the browser records once, which the server keeps in the session rather than in the
    /// snapshot, so it survives a page reload.
    #[livewire(session(key = "counter-selection"))]
    pub selection: i64,
    /// The instance's identity, which the browser may see but never change.
    #[livewire(locked)]
    pub id: String,
    /// Not on the wire: the component keeps it from one render to the next within a request.
    #[livewire(skip)]
    pub renders: u32,
}

#[component(isolate, transition = "fade")]
impl Counter {
    /// Starts at the count the page passed, or at zero.
    pub fn mount(&mut self, count: Option<i32>) {
        self.count = count.unwrap_or(0);
        self.step = 1;
        self.id = laravel::str::random(20);
        self.label = "Counter".to_owned();
    }

    pub fn increment(&mut self) {
        self.count += self.step.max(1);
    }

    pub fn decrement(&mut self) {
        self.count -= self.step.max(1);
    }

    pub fn reset(&mut self) {
        self.count = 0;
    }

    /// Runs when the page dispatches `counter-reset`, which the browser may trigger.
    #[livewire(on = "counter-reset")]
    pub fn reset_from_event(&mut self) {
        self.count = 0;
    }

    /// The browser sends this call ahead of the others.
    #[livewire(async)]
    pub fn refresh_later(&mut self) {
        self.step = self.step.max(1);
    }

    /// Answers with JSON instead of new markup, for a caller that only wants the value.
    #[livewire(json)]
    pub fn report(&mut self) -> serde_json::Value {
        serde_json::json!({"count": self.count, "doubled": self.count * 2})
    }

    /// Twice the count, computed for the template rather than stored on the wire.
    #[livewire(computed)]
    pub fn doubled(&self) -> i32 {
        self.count * 2
    }

    /// Records the browser's choice in the session.
    pub fn select(&mut self, value: i64) {
        self.selection = value;
    }

    /// Sends the count as a file instead of rendering the component again.
    pub fn export(&mut self, context: &mut ComponentContext) {
        context.download("counter.csv", format!("count,{}\n", self.count), "text/csv");
    }

    /// Adds `by` to the count, which the browser passes as a positionally or a named parameter.
    pub fn add(&mut self, by: i32) {
        self.count += by;
    }

    /// Announces the new count to the page, which listens for the event.
    pub fn announce(&mut self, context: &mut ComponentContext) {
        context.push_effect(
            "dispatches",
            json!({"name": "counter-announced", "params": {"count": self.count}}),
        );
    }

    /// Runs a little script in the browser, through the `xjs` effect.
    pub fn celebrate(&mut self, context: &mut ComponentContext) {
        context.xjs(format!("window.__counterCelebrated = {}", self.count));
    }

    /// Leaves the page, which the browser follows without rendering the component again.
    pub fn leave(&mut self, context: &mut ComponentContext) {
        context.add_effect("redirect", json!("/"));
    }

    /// Answers without new markup, for a caller that only wants the effect.
    #[livewire(renderless)]
    pub fn quietly(&mut self) {}

    /// Validates every field against the rules it declares, recording the messages the browser
    /// reads from `$errors`.
    pub async fn save(&mut self, context: &mut ComponentContext) {
        context.validate(self).await.ok();
    }

    /// A JSON action that validates first, so a failure answers in `returnsMeta` rather than the
    /// HTML error bag alone.
    #[livewire(json)]
    pub async fn report_validated(&mut self, context: &mut ComponentContext) -> serde_json::Value {
        if context.validate(self).await.is_err() {
            return json!(null);
        }

        json!({ "label": self.label })
    }

    /// The action guarded by the gate registered in the provider, which proves the shared check.
    #[livewire(authorize(gate("counter-open")))]
    pub fn gated(&mut self) {
        self.count += 1;
    }

    /// The gate the browser can reach: it is registered to allow this demo, so the button shows
    /// the passing path while the refusing gates stay in the test suite.
    #[livewire(authorize(gate("counter-live")))]
    pub fn gated_live(&mut self) {
        self.count += 1;
    }

    /// The action whose gate was never registered, which must refuse rather than open.
    #[livewire(authorize(gate("counter-missing")))]
    pub fn missing_gate(&mut self) {
        self.count += 1;
    }

    /// The action a policy refuses, which proves the authorization path.
    #[livewire(authorize(deny))]
    pub fn secret(&mut self) -> &'static str {
        "the answer is 42"
    }

    /// The action whose policy fails, which is the server's fault rather than a refusal.
    #[livewire(authorize(explode))]
    pub fn fragile(&mut self) -> &'static str {
        "unreachable"
    }
}
