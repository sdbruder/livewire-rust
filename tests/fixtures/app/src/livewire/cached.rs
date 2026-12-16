//! A computed value the cache keeps, and model rows fetched in the update's async phase.

use std::sync::atomic::{AtomicI64, Ordering};

use livewire::LivewireComponent;
use livewire::component;
use livewire::models::{LazyCollection, LazyModel};

use crate::models::Post;

/// Counts how many times the cached computed property actually ran, across requests.
static EVALUATIONS: AtomicI64 = AtomicI64::new(0);

/// Counts how many times the persisted computed property actually ran, across requests.
static PERSISTED_EVALUATIONS: AtomicI64 = AtomicI64::new(0);

/// Counts how many times the tagged cached computed property actually ran, across requests.
static TAGGED_EVALUATIONS: AtomicI64 = AtomicI64::new(0);

/// Counts how many times the tagged persisted computed property actually ran, across requests.
static TAGGED_PERSISTED_EVALUATIONS: AtomicI64 = AtomicI64::new(0);

/// A component whose computed value is cached and whose rows load before the render.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.cached")]
pub struct Cached {
    /// A row fetched by key in the async phase.
    #[livewire(model)]
    pub lazy: LazyModel<Post>,
    /// Rows fetched in one batch in the async phase.
    #[livewire(model)]
    pub lazy_many: LazyCollection<Post>,
}

#[component]
impl Cached {
    /// A value the cache keeps for 30 seconds; each real evaluation bumps the shared counter.
    #[livewire(computed(cache, seconds = 30))]
    pub fn cached_label(&self) -> String {
        let count = EVALUATIONS.fetch_add(1, Ordering::Relaxed) + 1;
        format!("evaluation-{count}")
    }

    /// A value cached under the component's ID; each real evaluation bumps the second counter.
    #[livewire(computed(persist, seconds = 30))]
    pub fn persisted_label(&self) -> String {
        let count = PERSISTED_EVALUATIONS.fetch_add(1, Ordering::Relaxed) + 1;
        format!("persisted-{count}")
    }

    /// A value cached under two tags; flushing either tag recomputes it.
    #[livewire(computed(cache, seconds = 30, tags("posts", "users")))]
    pub fn tagged_label(&self) -> String {
        let count = TAGGED_EVALUATIONS.fetch_add(1, Ordering::Relaxed) + 1;
        format!("tagged-{count}")
    }

    /// A persisted value cached under the `posts` tag.
    #[livewire(computed(persist, seconds = 30, tags("posts")))]
    pub fn tagged_persisted_label(&self) -> String {
        let count = TAGGED_PERSISTED_EVALUATIONS.fetch_add(1, Ordering::Relaxed) + 1;
        format!("tagged-persisted-{count}")
    }

    /// Invalidates both tagged computed values through the `posts` tag.
    pub async fn flush_posts(&mut self) -> Result<(), livewire::LivewireError> {
        livewire::computed::flush_tags(["posts"])
            .await
            .map_err(|error| livewire::LivewireError::Database {
                message: error.to_string(),
            })
    }

    /// Points the lazy fields at rows; the pipeline fetches them before this response renders.
    pub fn load(&mut self) {
        self.lazy = LazyModel::referencing(1);
        self.lazy_many = LazyCollection::referencing(vec![1, 2]);
    }
}
