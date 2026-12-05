#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.profile")]
pub struct Profile {
    #[livewire(form)]
    pub preferences: Preferences,
}

#[component]
impl Profile {
    pub fn reject(&mut self, context: &mut ComponentContext) {
        context.add_error("preferences.name", "The name is taken.");
    }
}

// In the counter, a declared rule runs on the save action:
#[livewire(validate(required, max_length(10)))]
pub label: String,

// and the view reads the message back:
{% if error("label") %}{{ error("label") }}{% endif %}
