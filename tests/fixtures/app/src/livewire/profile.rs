//! A form object: a struct of fields that crosses the wire as one plain object, and the component
//! that owns it.

use livewire::component::ComponentContext;
use livewire::{LivewireComponent, component};

/// The fields of a profile form. It is not a component: it never renders, and it crosses the wire
/// as `{name, newsletter}` rather than as a reference.
#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct Preferences {
    /// The name the browser edits.
    pub name: String,
    /// Whether the browser subscribed, which the browser flips.
    pub newsletter: bool,
}

/// A component whose only state is a form object, updated through dotted paths.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.profile")]
pub struct Profile {
    /// The form the page binds with `wire:model="preferences.name"`.
    #[livewire(form)]
    pub preferences: Preferences,
}

#[component]
impl Profile {
    /// Records a validation error for one field, which the browser reads from `$errors`.
    pub fn reject(&mut self, context: &mut ComponentContext) {
        context.add_error("preferences.name", "The name is taken.");
    }
}
