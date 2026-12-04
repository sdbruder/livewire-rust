use livewire::{LivewireComponent, component};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
pub struct Bad;

#[component(sticky)]
impl Bad {}

fn main() {}
