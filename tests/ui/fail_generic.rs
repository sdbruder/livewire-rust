use livewire::LivewireComponent;

#[derive(Default, LivewireComponent)]
pub struct Bad<T> {
    pub value: T,
}

fn main() {}
