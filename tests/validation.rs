//! The declared rules, as the framework runs them.

use livewire::LivewireComponent;
use livewire::component::LivewireState;
use serde_json::{Map, Value};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Form {
    #[livewire(validate(required, max_length(3)))]
    name: String,
    #[livewire(validate(max_length(3)))]
    note: String,
}

fn data(form: &Form) -> Map<String, Value> {
    let mut data = Map::new();
    form.dehydrate_fields(&mut data);

    data
}

#[tokio::test]
async fn an_empty_required_field_is_rejected() {
    let form = Form::default();

    let result = form.validation_rules().validate(&data(&form)).await;

    assert!(result.is_err(), "an empty `required` field must fail");
}

#[tokio::test]
async fn a_field_without_required_may_be_empty() {
    let form = Form {
        name: "ok".to_owned(),
        note: String::new(),
    };

    form.validation_rules()
        .validate(&data(&form))
        .await
        .expect("an empty `note` is allowed");
}

#[tokio::test]
async fn a_value_past_max_length_is_rejected() {
    let form = Form {
        name: "toolong".to_owned(),
        note: String::new(),
    };

    let result = form.validation_rules().validate(&data(&form)).await;

    assert!(result.is_err(), "`toolong` is longer than three");
}
