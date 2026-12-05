#[component]
impl Streamer {
    /// Writes lines into the element marked `wire:stream="log"`.
    pub fn run(&mut self, context: &mut ComponentContext) {
        for line in ["one", "two", "three"] {
            // The frame shows the line as the action runs; the field keeps it,
            // because the response's own markup replaces what the frames appended.
            context.stream("log", format!("<div data-line>{line}</div>"));
            self.lines.push(line.to_owned());
        }
    }
}
