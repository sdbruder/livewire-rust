//! The feature lab: one page that mounts a component for every capability the port ships, in the
//! order the documentation lists them. It is the example where each section names the mechanism it
//! proves, so a reader can open the source beside it.

use livewire::LivewireComponent;
use livewire::component;
use livewire::component::ComponentContext;
use serde_json::json;

/// The tour itself. Its view extends the layout and embeds the other demos, which is what a page
/// component is: a component whose markup is the document.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.lab-page")]
pub struct LabPage {
    /// Not on the wire: the tour counts its own mounts for the page.
    #[livewire(skip)]
    pub mounts: u32,
}

#[component(title = "Feature lab")]
impl LabPage {
    pub fn mount(&mut self) {
        self.mounts += 1;
    }
}

/// The effects a component can answer with besides new markup: a JSON return, an async call, a
/// renderless call, an `xjs` evaluation, and the once-per-type `@assets` and `@script` blocks.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.lab-effects")]
pub struct LabEffects {
    /// The number every action moves, which the template shows.
    pub count: i64,
    /// How many of the silent actions ran, so a renderless call is still visible afterwards.
    pub fired: u32,
    /// Whether the late child, which ships its own module, has been mounted.
    pub show_child: bool,
}

#[component]
impl LabEffects {
    pub fn mount(&mut self) {
        self.count = 1;
    }

    /// Answers with new markup.
    pub fn bump(&mut self) {
        self.count += 1;
    }

    /// Mounts a child during an update, so its script module is announced as `childScriptModules`.
    pub fn mount_child(&mut self) {
        self.show_child = true;
    }

    /// Answers with JSON instead: the browser's `$wire.report()` resolves to this value.
    #[livewire(json)]
    pub fn report(&mut self) -> serde_json::Value {
        json!({"count": self.count, "doubled": self.count * 2})
    }

    /// The browser sends this call ahead of the others, so a slow body starts first.
    #[livewire(async)]
    pub fn refresh_later(&mut self) {
        self.fired += 1;
    }

    /// Answers without markup: the state changes, and the browser keeps what it has.
    #[livewire(renderless)]
    pub fn quietly(&mut self) {
        self.fired += 1;
    }

    /// An async body the runtime awaits before it renders the answer.
    pub async fn slow(&mut self) {
        self.count += 10;
    }

    /// Runs a statement in the browser, through the `xjs` effect; an assertion reads it.
    pub fn celebrate(&mut self, context: &mut ComponentContext) {
        context.xjs(format!("window.__labCelebrations = {}", self.count));
    }
}

/// A component that moves part of its markup out of the DOM tree, and keeps one input across the
/// page's updates.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.lab-teleport")]
pub struct LabTeleport {
    /// Whether the teleported dialog is shown.
    pub open: bool,
    /// The text the persisted input holds.
    pub draft: String,
    /// What `send` kept, so the browser sees the value travel.
    pub sent: String,
    /// The text the persisted element holds, which outlives a re-render.
    pub kept: String,
}

#[component]
impl LabTeleport {
    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn send(&mut self) {
        self.sent = self.draft.clone();
        self.open = false;
    }
}
