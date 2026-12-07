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

    /// Points the lazy fields at rows; the pipeline fetches them before this response renders.
    pub fn load(&mut self) {
        self.lazy = LazyModel::referencing(1);
        self.lazy_many = LazyCollection::referencing(vec![1, 2]);
    }
}
