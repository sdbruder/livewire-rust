//! A component may not implement `authorize` itself: each action declares its own policy.

use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Guarded {
    count: i32,
}

#[component]
impl Guarded {
    pub fn secret(&mut self) -> i32 {
        self.count
    }

    async fn authorize(&mut self, method: &str, _context: &livewire::component::ComponentContext) -> livewire::component::Result<bool> {
        Ok(method != "secret")
    }
}

fn main() {}
