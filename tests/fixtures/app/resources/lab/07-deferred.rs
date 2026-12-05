#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.deferred")]
pub struct Deferred {
    pub title: String,
}

// The first render is a placeholder; the browser's `wire:init` renders the view.
#[component(lazy)]
impl Deferred {}
