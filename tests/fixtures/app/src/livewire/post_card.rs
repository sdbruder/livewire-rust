//! A component that holds a model as a reference, which the update pipeline fetches.

use livewire::LivewireComponent;
use livewire::component;
use livewire::models::ModelRef;

use crate::models::Post;

/// One post, which crosses the wire as its class and key rather than as the row.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-card")]
pub struct PostCard {
    /// The post the page shows.
    #[livewire(model)]
    pub post: ModelRef<Post>,
    /// A legacy direct row, enabled by `legacy_model_binding`.
    #[livewire(model)]
    pub legacy: Option<Post>,
}

#[component]
impl PostCard {
    /// Points the card at a post, which the pipeline fetches before this response renders.
    pub fn load(&mut self, id: i64) {
        self.post = ModelRef::referencing(id);
    }

    /// Loads the legacy direct field.
    pub async fn load_legacy(&mut self, id: i64) {
        if let Ok(row) = Post::query().find(id).await {
            self.legacy = row;
        }
    }
}
