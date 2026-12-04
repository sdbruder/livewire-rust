use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct Bad;

#[component]
impl Bad {
    #[livewire(cached)]
    pub fn run(&mut self) {}
}

fn main() {}
