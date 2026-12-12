//! A component whose view lives in a directory as `index`, which the view finder tries.

use livewire::LivewireComponent;

/// A component with no `view` option: its default view is `livewire.index-view`.
#[derive(Default, LivewireComponent)]
pub struct IndexView {
    /// A value the view prints.
    pub label: String,
}

#[livewire::component]
impl IndexView {}
