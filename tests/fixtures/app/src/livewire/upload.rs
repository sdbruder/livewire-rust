//! A component that accepts one file, which the browser uploads to a signed URL.

use livewire::LivewireComponent;
use livewire::component;
use livewire::synthesizers::File;

/// Holds the temporary file's name once the upload finishes.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    /// The stored temporary file name, after the browser finishes the signed upload.
    #[livewire(synth(livewire::synthesizers::File))]
    pub photo: File,
}

#[component]
impl Upload {}
