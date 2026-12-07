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
    /// The element-target content, kept so the final markup still carries it.
    pub target: String,
    /// The ref-target content, kept for the same reason.
    pub reference: String,
}

#[component]
impl Streamer {
    /// Streams into an element selector and a `wire:ref` target.
    pub fn run_targets(&mut self, context: &mut ComponentContext) {
        self.target = "element".to_owned();
        self.reference = "ref".to_owned();
        context.stream_element("[data-target]", "<b data-target-content>element</b>", false);
        context.stream_ref("target-ref", "<b data-ref-content>ref</b>", true);
    }

    /// Writes three lines with a pause between them, so the browser sees each frame arrive.
    pub async fn run_slow(&mut self, context: &mut ComponentContext) {
        for (index, line) in ["one", "two", "three"].into_iter().enumerate() {
            context.stream("log", format!("<div data-line>{line}</div>"));
            self.lines.push(line.to_owned());

            if index < 2 {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
            }
        }
    }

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
