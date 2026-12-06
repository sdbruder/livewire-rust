//! A component that changes the request locale and keeps it in the snapshot.

use livewire::LivewireComponent;
use livewire::component;
use livewire::component::ComponentContext;

/// Shows the request locale and lets the browser switch it.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.locale")]
pub struct LocaleDemo {
    /// Not on the wire; the request locale is the value the view reads.
    #[livewire(skip)]
    pub marker: (),
}

#[component]
impl LocaleDemo {
    /// Switches to Portuguese.
    pub fn portuguese(&mut self, context: &mut ComponentContext) {
        context.set_locale("pt_BR");
    }

    /// Switches back to English.
    pub fn english(&mut self, context: &mut ComponentContext) {
        context.set_locale("en");
    }
}
