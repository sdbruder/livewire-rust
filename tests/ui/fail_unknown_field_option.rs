use livewire::LivewireComponent;

#[derive(Default, LivewireComponent)]
pub struct Bad {
    #[livewire(shareable)]
    pub value: String,
}

fn main() {}
