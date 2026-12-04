//! A component that uses every field form and action option the macros accept.

use livewire::component::ComponentContext;
use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-editor")]
pub struct PostEditor {
    pub title: String,
    pub tags: Vec<String>,
    #[livewire(locked)]
    pub id: String,
    #[livewire(modelable)]
    pub draft: bool,
    #[livewire(url(as = "q", use = "replace", always_show = true, except = "page"))]
    pub search: String,
    #[livewire(session(key = "post-{id}"))]
    pub selection: i64,
    #[livewire(synth(livewire::synthesizers::Arr))]
    pub extra: livewire::synthesizers::Arr,
    #[livewire(validate(required, max_length(255)))]
    pub summary: String,
    #[livewire(skip)]
    pub scratch: Vec<u8>,
}

#[component(lazy, defer, isolate, layout = "layouts.app", title = "Posts", transition = "fade")]
impl PostEditor {
    pub fn mount(&mut self, title: Option<String>) {
        self.title = title.unwrap_or_default();
    }

    pub fn save(&mut self, title: String, tags: Option<Vec<String>>) -> Result<(), livewire::LivewireError> {
        self.title = title;
        self.tags = tags.unwrap_or_default();
        Ok(())
    }

    pub fn reveal(&mut self) -> String {
        self.title.clone()
    }

    #[livewire(renderless)]
    pub fn hide(&mut self) {}

    #[livewire(json)]
    pub fn report(&mut self) -> serde_json::Value {
        serde_json::json!({"title": self.title})
    }

    #[livewire(async)]
    pub fn refresh_later(&mut self) {}

    #[livewire(on = "post-saved")]
    pub fn after_save(&mut self, context: &mut ComponentContext) {
        context.push_effect("dispatches", serde_json::json!("saved"));
    }
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>{{ title }}</div>")]
pub struct Inline {
    pub title: String,
}

#[component]
impl Inline {}

fn main() {}
