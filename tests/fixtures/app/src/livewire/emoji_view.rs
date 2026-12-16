//! A component whose view file carries the counting emoji, addressed by its plain name.

use livewire::LivewireComponent;
use livewire::component;

/// A counter whose markup lives in `⚡emoji-view.livewire`, which the default view finds.
///
/// The component declares no `view` option: its default view is `livewire.emoji-view`, and the
/// renderer accepts the emoji-prefixed file for it.
#[derive(Default, LivewireComponent)]
pub struct EmojiView {
    /// The number the view shows.
    pub count: i64,
}

#[component]
impl EmojiView {
    /// Adds one, so an update renders the emoji-named view too.
    pub fn increment(&mut self) {
        self.count += 1;
    }
}

/// A counter whose markup lives in the emoji-named directory `⚡folder-view/folder-view.livewire`.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.folder-view")]
pub struct FolderView {
    /// The number the view shows.
    pub count: i64,
}

#[component]
impl FolderView {
    /// Adds one, so an update resolves the emoji-directory view again.
    pub fn increment(&mut self) {
        self.count += 1;
    }
}
