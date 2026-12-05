//! A component that holds an optional row and a list of rows by reference.

use livewire::LivewireComponent;
use livewire::component;
use livewire::models::ModelRef;

use crate::models::Post;

/// The three shapes a `model` field may declare; the pipeline fetches each key before render.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.model-shapes")]
pub struct ModelShapes {
    /// A nullable relation: `None` crosses as `null` and hydrates back to `None`.
    #[livewire(model)]
    pub maybe: Option<ModelRef<Post>>,
    /// A list of references: one key per row, fetched in order.
    #[livewire(model)]
    pub many: Vec<ModelRef<Post>>,
}

#[component]
impl ModelShapes {
    /// Points the optional relation at a post.
    pub fn choose(&mut self, id: i64) {
        self.maybe = Some(ModelRef::referencing(id));
    }

    /// Points the list at two posts.
    pub fn load_pair(&mut self, first: i64, second: i64) {
        self.many = vec![ModelRef::referencing(first), ModelRef::referencing(second)];
    }

    /// Points the list at one post and clears the optional relation.
    pub fn swap(&mut self, id: i64) {
        self.many = vec![ModelRef::referencing(id)];
        self.maybe = None;
    }
}
