//! A parent that passes a reactive prop to a child, so an unchanged child can skip its render.

use livewire::LivewireComponent;
use livewire::component;

/// The child: its `step` is driven by the parent, and the browser commits it on every request.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.nested-child")]
pub struct NestedChild {
    /// The step the parent passes.
    #[livewire(reactive)]
    pub step: i64,
}

#[component]
impl NestedChild {}

/// The parent: its own step decides what the child receives.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.nested-wrapper")]
pub struct NestedWrapper {
    /// The step the child is given.
    pub step: i64,
}

#[component]
impl NestedWrapper {
    /// Changes the step the child is given, so the child has to render.
    pub fn bump(&mut self) {
        self.step += 1;
    }
}
