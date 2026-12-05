//! A component that streams lines into its own markup while its action runs.

use livewire::LivewireComponent;
use livewire::component;
use livewire::component::ComponentContext;

/// Streams three lines, one frame each, when its action runs.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.streamer")]
pub struct Streamer {
    /// The lines written so far, which the markup renders after the response arrives.
    pub lines: Vec<String>,
}

#[component]
impl Streamer {
    /// Writes three lines into the element marked `wire:stream="log"`.
    pub fn run(&mut self, context: &mut ComponentContext) {
        for line in ["one", "two", "three"] {
            // The frame shows the line as the action runs; the field keeps it, because the
            // response's own markup replaces whatever the frames appended.
            context.stream("log", format!("<div data-line>{line}</div>"));
            self.lines.push(line.to_owned());
        }
    }
}
