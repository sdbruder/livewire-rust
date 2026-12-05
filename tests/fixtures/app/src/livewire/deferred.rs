//! A lazy component: its first render is a placeholder, and the browser asks for the real view.

use livewire::LivewireComponent;
use livewire::component;

/// A component that renders its heading only after the page has loaded.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.deferred")]
pub struct Deferred {
    /// The heading, which the page passes as a prop.
    pub title: String,
}

#[component(lazy)]
impl Deferred {}
