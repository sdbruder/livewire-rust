//! Tagged computed properties compile; tags key cached values and invalidate on a flush.

use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>{{ cached }} {{ persisted }}</div>")]
pub struct Tagged {
    pub count: i32,
}

#[component]
impl Tagged {
    /// Cached by the component's name with two tags.
    #[livewire(computed(cache, tags("posts", "users")))]
    pub fn cached(&self) -> i32 {
        self.count
    }

    /// Cached under the component's ID with one tag.
    #[livewire(computed(persist, tags("posts")))]
    pub fn persisted(&self) -> i32 {
        self.count
    }

    /// Tags with no cache option have no effect, as upstream.
    #[livewire(computed(tags("ignored-without-cache")))]
    pub fn plain(&self) -> i32 {
        self.count
    }
}

fn main() {}
