use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct Bad {
    pub count: i32,
}

#[component]
impl Bad {
    /// `tags` needs a tagged cache store, which laravel-rust's cache does not provide.
    #[livewire(computed(cache, tags("posts")))]
    pub fn doubled(&self) -> i32 {
        self.count * 2
    }
}

fn main() {}
