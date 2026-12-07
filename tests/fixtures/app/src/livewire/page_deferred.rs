//! A page component that renders its body after the document has loaded.

use livewire::LivewireComponent;
use livewire::component;

/// The whole page, rendered by one component whose body arrives on a second request.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.page-deferred")]
pub struct PageDeferred {
    /// The heading, which the route passes as a prop.
    pub title: String,
}

#[component(defer, title = "A deferred page")]
impl PageDeferred {
    /// Sets the heading the route passed.
    pub fn mount(&mut self, title: Option<String>) {
        self.title = title.unwrap_or_else(|| "A deferred page".to_owned());
    }
}
