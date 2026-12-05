//! A parent value bound to a child field, as Livewire's `wire:model` does across components.

use livewire::LivewireComponent;
use livewire::component;

/// The child: its `value` is bound to the parent's field through the directive the parent writes.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.modelable-field")]
pub struct ModelableField {
    /// The bound value.
    #[livewire(modelable)]
    pub value: String,
}

#[component]
impl ModelableField {}

/// The parent: it owns the value and renders the bound child.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.modelable")]
pub struct Modelable {
    /// The value the child binds to.
    pub name: String,
}

#[component]
impl Modelable {
    /// The initial value, so the child renders seeded on the first page.
    pub fn mount(&mut self) {
        self.name = "Ada".to_owned();
    }

    /// Changes the value on the server, which the child takes on the next response.
    pub fn rename(&mut self) {
        self.name = "from the server".to_owned();
    }
}
