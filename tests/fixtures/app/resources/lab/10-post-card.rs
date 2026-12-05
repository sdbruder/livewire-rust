#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-card")]
pub struct PostCard {
    #[livewire(model)]
    pub post: ModelRef<Post>,
}

#[component]
impl PostCard {
    /// The snapshot keeps the key; the pipeline fetches the row before the answer renders.
    pub fn load(&mut self, id: i64) {
        self.post = ModelRef::referencing(id);
    }
}
