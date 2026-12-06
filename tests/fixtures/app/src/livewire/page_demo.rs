//! A page component: its view extends the layout, so the component is the page.

use livewire::LivewireComponent;
use livewire::component;
use livewire::component::Component;

/// The whole page, rendered by one component.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.page-demo")]
pub struct PageDemo {
    /// The heading, which the route passes as a prop.
    pub title: String,
    /// A number the page's button changes, so the page is live.
    pub clicks: i64,
}

#[component(title = "A page component")]
impl PageDemo {
    /// Sets the heading the route passed.
    pub fn mount(&mut self, title: Option<String>) {
        self.title = title.unwrap_or_else(|| "A page component".to_owned());
        self.disable_back_button_cache();
    }

    /// Counts one click.
    pub fn click(&mut self) {
        self.clicks += 1;
    }
}
