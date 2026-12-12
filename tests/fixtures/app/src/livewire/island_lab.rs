//! Islands that prove an update renders only the island it targets.

use livewire::LivewireComponent;
use livewire::component;
use livewire::component::{Component, ComponentContext};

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

    /// Adds one and streams the `feed` island while the action runs.
    pub fn stream_feed(&mut self, context: &mut ComponentContext) {
        self.count += 1;
        let _ = self.stream_island(context, "feed", "morph");
    }
}
