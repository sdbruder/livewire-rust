//! A component that accepts one file, which the browser uploads to a signed URL.

use livewire::LivewireComponent;
use livewire::component;

/// Holds the temporary file's name once the upload finishes.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    /// The stored file, as `livewire-file:<name>`.
    pub photo: String,
}

#[component]
impl Upload {}
