use livewire::LivewireComponent;

#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.bad", inline = "<div></div>")]
pub struct Bad {
    pub value: String,
}

fn main() {}
