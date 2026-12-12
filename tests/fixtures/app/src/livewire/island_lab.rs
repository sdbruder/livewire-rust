//! Islands that prove an update renders only the island it targets.

use livewire::LivewireComponent;
use livewire::component;

/// A shared counter, plus islands that render it under different rules.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.island-lab")]
pub struct IslandLab {
    /// The value every island reads.
    pub count: i64,
}

#[component]
impl IslandLab {
    /// Adds one, so the next render shows whether an island re-ran.
    pub fn increment(&mut self) {
        self.count += 1;
    }
}
