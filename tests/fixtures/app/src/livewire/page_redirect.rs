//! A page component that redirects as soon as it mounts.

use livewire::component::ComponentContext;
use livewire::{LivewireComponent, component};
use serde_json::json;

/// The page component whose mount hook sends the browser to the page demo.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.page-redirect")]
pub struct PageRedirect {}

#[component(title = "Redirecting page")]
impl PageRedirect {
    /// Leaves for the page demo before the page body renders.
    pub fn mount(&mut self, context: &mut ComponentContext) {
        context.add_effect("redirect", json!("/livewire/page-demo"));
    }
}
