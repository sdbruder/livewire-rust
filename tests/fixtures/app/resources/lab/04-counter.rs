/// The page may dispatch this event; the component listens.
#[livewire(on = "counter-reset")]
pub fn reset_from_event(&mut self) {
    self.count = 0;
}

/// Tells the page the new count.
pub fn announce(&mut self, context: &mut ComponentContext) {
    context.push_effect(
        "dispatches",
        json!({"name": "counter-announced", "params": {"count": self.count}}),
    );
}

/// Runs a statement in the browser once the answer morphed.
pub fn celebrate(&mut self, context: &mut ComponentContext) {
    context.xjs(format!("window.__counterCelebrated = {}", self.count));
}
