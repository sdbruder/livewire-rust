//! A model reference's wire form, its class check, and a missing row.
#![cfg(feature = "database")]

use laravel::model::Model as _;
use livewire::error::LivewireError;
use livewire::models::ModelRef;
use livewire::synthesizers::Synth;
use serde_json::{Map, Value, json};

#[laravel::model::model(table = "widgets")]
struct Widget {
    id: i64,
    name: String,
}

#[test]
fn the_reference_carries_the_key_and_the_class() {
    let reference = ModelRef::<Widget>::referencing(7);

    let (value, meta) = reference.dehydrate().expect("a reference has a wire form");

    assert_eq!(value, json!(7), "the key is the value");
    assert_eq!(meta["s"], json!("mdl"));
    assert_eq!(meta["class"], json!("widget"), "the class is the model's morph name");
    assert_eq!(Widget::META.morph, "widget");
}

#[test]
fn an_empty_reference_crosses_as_null() {
    let (value, meta) = ModelRef::<Widget>::default()
        .dehydrate()
        .expect("a reference has a wire form");

    assert_eq!(value, Value::Null);
    assert_eq!(meta["class"], json!("widget"));
}

#[test]
fn hydrating_rebuilds_an_unresolved_reference() {
    let meta = Map::from_iter([("s".to_owned(), json!("mdl")), ("class".to_owned(), json!("widget"))]);

    let reference = ModelRef::<Widget>::hydrate(&json!(9), Some(&meta)).expect("a key hydrates");

    assert_eq!(reference.key(), Some(&9));
    assert!(
        reference.get().is_none(),
        "the row is fetched by the pipeline, not by hydration"
    );
    assert_eq!(reference.unresolved(), Some(&9));
}

#[test]
fn another_class_is_refused() {
    let meta = Map::from_iter([("s".to_owned(), json!("mdl")), ("class".to_owned(), json!("post"))]);

    let error = ModelRef::<Widget>::hydrate(&json!(9), Some(&meta)).expect_err("a post is not a widget");

    assert!(error.to_string().contains("cannot hydrate"), "{error}");
}

#[test]
fn a_missing_row_names_the_class_and_the_key() {
    let mut reference = ModelRef::<Widget>::referencing(42);

    let error = reference.found(None).expect_err("no row");

    assert!(matches!(error, LivewireError::ModelNotFound { ref class, ref key } if class == "widget" && key == "42"));
}

#[test]
fn a_refused_row_keeps_the_key_it_asked_for() {
    let mut reference = ModelRef::<Widget>::referencing(42);

    let _ = reference.found(None);

    assert_eq!(
        reference.key(),
        Some(&42),
        "the reference still names what it looked for"
    );
    assert!(reference.get().is_none());
}
