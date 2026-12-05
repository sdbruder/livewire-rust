#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.counter")]
pub struct Counter {
    pub count: i32,
    pub step: i32,
    #[livewire(locked)]
    pub id: String,
}

#[livewire::component]
impl Counter {
    pub fn increment(&mut self) {
        self.count += self.step.max(1);
    }

    pub fn add(&mut self, by: i32) {
        self.count += by;
    }
}
