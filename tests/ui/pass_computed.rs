//! Computed properties with every caching option the macro accepts.

use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>{{ doubled }} {{ cached }} {{ persisted }}</div>")]
pub struct Computed {
    pub count: i32,
}

#[component]
impl Computed {
    /// Memoized for the request only.
    #[livewire(computed)]
    pub fn doubled(&self) -> i32 {
        self.count * 2
    }

    /// Cached by the component's name for 30 seconds.
    #[livewire(computed(cache, seconds = 30))]
    pub fn cached(&self) -> String {
        format!("{}", self.count)
    }

    /// Cached by the component's ID, with an explicit key.
    #[livewire(computed(persist = true, key = "computed-persisted"))]
    pub fn persisted(&self) -> i64 {
        i64::from(self.count)
    }
}

fn main() {}
