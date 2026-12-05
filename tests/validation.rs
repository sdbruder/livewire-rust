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

/// The rules added with the broader table, each exercised once.
#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Strict {
    #[livewire(validate(email))]
    email: String,
    #[livewire(validate(one_of(alpha|beta)))]
    choice: String,
    #[livewire(validate(integer))]
    count: String,
    #[livewire(validate(between(1, 5)))]
    level: i64,
    #[livewire(validate(regex("^[a-z]+$")))]
    slug: String,
    #[livewire(validate(url))]
    site: String,
}

fn strict_rules(strict: &Strict) -> laravel::validation::Rules {
    strict.validation_rules()
}

#[tokio::test]
async fn the_broader_rule_table_accepts_and_rejects() {
    let mut strict = Strict {
        email: "sergio@bruder.com.br".to_owned(),
        choice: "alpha".to_owned(),
        count: "42".to_owned(),
        level: 3,
        slug: "lowercase".to_owned(),
        site: "https://example.com".to_owned(),
    };
    strict_rules(&strict)
        .validate(&data_strict(&strict))
        .await
        .expect("every value satisfies its rule");

    strict.email = "not-an-email".to_owned();
    assert!(
        strict_rules(&strict).validate(&data_strict(&strict)).await.is_err(),
        "email"
    );

    let strict = Strict {
        email: "sergio@bruder.com.br".to_owned(),
        choice: "gamma".to_owned(),
        count: "4.5".to_owned(),
        level: 9,
        slug: "UPPER".to_owned(),
        site: "nope".to_owned(),
    };
    assert!(
        strict_rules(&strict).validate(&data_strict(&strict)).await.is_err(),
        "one_of, integer, between, regex, and url must each fail"
    );
}

fn data_strict(strict: &Strict) -> Map<String, Value> {
    let mut data = Map::new();
    strict.dehydrate_fields(&mut data);

    data
}
