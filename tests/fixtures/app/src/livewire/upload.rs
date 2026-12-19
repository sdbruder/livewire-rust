//! A component that accepts one file, which the browser uploads to a signed URL.

use livewire::LivewireComponent;
use livewire::component;
use livewire::synthesizers::File;

/// A nested form that holds upload fields beside a list of file names.
#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct UploadForm {
    /// A file uploaded to a nested field.
    #[livewire(synth(livewire::synthesizers::File))]
    pub attachment: File,
    /// Multiple file names uploaded to a nested array field.
    pub files: Vec<String>,
}

/// Holds the temporary file's name once the upload finishes.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.upload")]
pub struct Upload {
    /// The stored temporary file name, after the browser finishes the signed upload.
    #[livewire(synth(livewire::synthesizers::File))]
    pub photo: File,
    /// Nested upload fields reached through dotted paths.
    #[livewire(form)]
    pub form: UploadForm,
    /// A multiple upload field held as a plain array.
    pub photos: Vec<String>,
}

#[component]
impl Upload {}
