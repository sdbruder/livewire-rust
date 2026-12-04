use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct Bad {
    pub count: i32,
}

#[component]
impl Bad {
    /// Caching a computed property needs the cache store and an async phase, which this port does
    /// not implement yet, so the option is refused rather than silently ignored.
    #[livewire(computed(cache = true))]
    pub fn doubled(&self) -> i32 {
        self.count * 2
    }
}

fn main() {}
