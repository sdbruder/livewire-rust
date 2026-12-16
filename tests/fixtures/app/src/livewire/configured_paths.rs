//! Components whose views live in configured component locations and namespaces.

use livewire::{LivewireComponent, component};

/// A component whose view name resolves through `component_locations`.
#[derive(Default, LivewireComponent)]
#[livewire(view = "alternate-card")]
pub struct AlternateCard {
    /// The number the view shows.
    pub count: i64,
}

#[component]
impl AlternateCard {
    /// Adds one, so an update resolves the location-backed view again.
    pub fn increment(&mut self) {
        self.count += 1;
    }
}

/// A component whose view name resolves through `component_namespaces`.
#[derive(Default, LivewireComponent)]
#[livewire(view = "custom::card")]
pub struct NamespacedCard {
    /// The number the view shows.
    pub count: i64,
}

#[component]
impl NamespacedCard {
    /// Adds one, so an update resolves the namespaced view again.
    pub fn increment(&mut self) {
        self.count += 1;
    }
}
