//! A component with an island: an action inside it asks for the island's fragment, not the page's
//! markup.

use livewire::LivewireComponent;
use livewire::component;

/// A counter whose block is an island, so only that block crosses the wire back.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.ticker")]
pub struct Ticker {
    /// The number the island shows.
    pub count: i64,
}

#[component]
impl Ticker {
    /// Adds one, which the island re-renders alone.
    pub fn tick(&mut self) {
        self.count += 1;
    }
}
