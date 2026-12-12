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
