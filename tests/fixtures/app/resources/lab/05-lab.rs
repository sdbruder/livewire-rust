/// Answers with JSON: `$wire.report()` resolves to this value.
#[livewire(json)]
pub fn report(&mut self) -> serde_json::Value {
    json!({"count": self.count, "doubled": self.count * 2})
}

/// Changes state and sends a snapshot, but no markup.
#[livewire(renderless)]
pub fn quietly(&mut self) {
    self.fired += 1;
}

/// The browser sends this call ahead of the others.
#[livewire(async)]
pub fn refresh_later(&mut self) {
    self.fired += 1;
}

/// An async body the runtime awaits before it renders.
pub async fn slow(&mut self) {
    self.count += 10;
}
