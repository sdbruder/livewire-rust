use livewire::LivewireComponent;

#[derive(Default, LivewireComponent)]
pub struct Bad {
    #[livewire(skip, locked)]
    pub value: String,
}

fn main() {}
