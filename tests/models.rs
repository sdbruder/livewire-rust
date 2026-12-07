//! A model reference's wire form, its class check, and a missing row.
#![cfg(feature = "database")]

use laravel::model::Model as _;
use livewire::error::LivewireError;
use livewire::models::{LazyCollection, LazyModel, ModelRef};
use livewire::synthesizers::Synth;
use serde_json::{Map, Value, json};

#[laravel::model::model(table = "widgets")]
#[derive(Default)]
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

#[test]
fn an_optional_reference_crosses_as_null_or_a_key() {
    let absent: Option<ModelRef<Widget>> = None;
    let (value, meta) = absent.dehydrate().expect("a wire form");
    assert_eq!(value, Value::Null);
    assert_eq!(meta["class"], json!("widget"));
    assert!(
        Option::<ModelRef<Widget>>::hydrate(&Value::Null, Some(&meta))
            .expect("null hydrates")
            .is_none()
    );

    let present = Some(ModelRef::<Widget>::referencing(3));
    let (value, _) = present.dehydrate().expect("a wire form");
    assert_eq!(value, json!(3));
    let hydrated = Option::<ModelRef<Widget>>::hydrate(&json!(3), Some(&meta)).expect("a key hydrates");
    assert_eq!(hydrated.expect("some").key(), Some(&3));
}

#[test]
fn a_list_of_references_crosses_as_keys() {
    let list = vec![ModelRef::<Widget>::referencing(1), ModelRef::<Widget>::referencing(2)];
    let (value, meta) = list.dehydrate().expect("a wire form");
    assert_eq!(value, json!([1, 2]));
    assert_eq!(meta["class"], json!("widget"));

    let hydrated = Vec::<ModelRef<Widget>>::hydrate(&json!([4, 5]), Some(&meta)).expect("keys hydrate");
    let keys: Vec<_> = hydrated
        .iter()
        .filter_map(|reference| reference.key().copied())
        .collect();
    assert_eq!(keys, [4, 5]);
}

/// A component holding each shape a model field may declare.
#[derive(Default, livewire::LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Holder {
    #[livewire(model)]
    single: ModelRef<Widget>,
    #[livewire(model)]
    maybe: Option<ModelRef<Widget>>,
    #[livewire(model)]
    many: Vec<ModelRef<Widget>>,
}

#[test]
fn each_shape_crosses_the_wire() {
    use livewire::component::LivewireState as _;

    let holder = Holder {
        maybe: Some(ModelRef::<Widget>::referencing(2)),
        many: vec![ModelRef::<Widget>::referencing(1), ModelRef::<Widget>::referencing(3)],
        ..Holder::default()
    };

    let mut data = Map::new();
    holder.dehydrate_fields(&mut data);

    assert_eq!(data["single"], Value::Null, "an absent reference crosses as null");
    assert_eq!(data["maybe"], json!(2), "an optional reference crosses as its key");
    assert_eq!(data["many"], json!([1, 3]), "a list crosses as its keys");

    let meta = data["__meta__"].as_object().expect("metadata");
    assert_eq!(meta["maybe"]["class"], json!("widget"));
    assert_eq!(meta["many"]["s"], json!("mdl"));
}

#[test]
fn a_lazy_reference_carries_the_key_and_the_class() {
    let reference = LazyModel::<Widget>::referencing(7);

    let (value, meta) = reference.dehydrate().expect("a lazy reference has a wire form");

    assert_eq!(value, json!(7), "the key is the value");
    assert_eq!(meta["s"], json!("lmdl"));
    assert_eq!(meta["class"], json!("widget"));
}

#[test]
fn a_lazy_collection_crosses_as_keys() {
    let collection = LazyCollection::<Widget>::referencing(vec![1, 3]);

    let (value, meta) = collection.dehydrate().expect("a lazy collection has a wire form");

    assert_eq!(value, json!([1, 3]));
    assert_eq!(meta["s"], json!("lcl"));
    assert_eq!(meta["class"], json!("widget"));
}

#[test]
fn hydrating_rebuilds_an_unresolved_lazy_reference() {
    let meta = Map::from_iter([("s".to_owned(), json!("lmdl")), ("class".to_owned(), json!("widget"))]);

    let reference = LazyModel::<Widget>::hydrate(&json!(9), Some(&meta)).expect("a key hydrates");

    assert_eq!(reference.key(), Some(&9));
    assert!(reference.get().is_none(), "the row is fetched in the async phase");
    assert_eq!(reference.unresolved(), Some(&9));
}

#[test]
fn hydrating_rebuilds_an_unresolved_lazy_collection() {
    let meta = Map::from_iter([("s".to_owned(), json!("lcl")), ("class".to_owned(), json!("widget"))]);

    let collection = LazyCollection::<Widget>::hydrate(&json!([4, 5]), Some(&meta)).expect("keys hydrate");

    assert_eq!(collection.keys(), &[4, 5]);
    assert!(collection.get().is_empty(), "the rows are fetched in the async phase");
    assert_eq!(collection.unresolved(), &[4, 5]);
}

#[test]
fn a_default_model_crosses_without_a_key() {
    let value = livewire::models::legacy_value(&Widget::default());
    assert_eq!(livewire::models::legacy_key(&value), &Value::Null);

    let list = livewire::models::legacy_list_value(&[Widget::default()]);
    assert_eq!(livewire::models::legacy_key(&list), &json!([null]));
}

#[test]
fn a_missing_lazy_row_names_the_class_and_the_key() {
    let mut reference = LazyModel::<Widget>::referencing(42);

    let error = reference.found(None).expect_err("no row");

    assert!(matches!(error, LivewireError::ModelNotFound { ref class, ref key } if class == "widget" && key == "42"));
}

#[test]
fn a_lazy_collection_names_the_first_missing_key() {
    let mut collection = LazyCollection::<Widget>::referencing(vec![1, 2]);

    let error = collection.found(Vec::new()).expect_err("no key has a row");

    assert!(matches!(error, LivewireError::ModelNotFound { ref class, ref key } if class == "widget" && key == "1"));
}

#[test]
fn a_lazy_shape_of_another_class_is_refused() {
    let meta = Map::from_iter([("s".to_owned(), json!("lmdl")), ("class".to_owned(), json!("post"))]);

    let error = LazyModel::<Widget>::hydrate(&json!(9), Some(&meta)).expect_err("a post is not a widget");

    assert!(error.to_string().contains("cannot hydrate"), "{error}");
}

/// A component holding each lazy shape, so the derive's wire form is exercised too.
#[derive(Default, livewire::LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct LazyHolder {
    #[livewire(model)]
    lazy: LazyModel<Widget>,
    #[livewire(model)]
    lazy_many: LazyCollection<Widget>,
}

#[test]
fn the_derive_writes_and_reads_lazy_shapes() {
    use livewire::component::LivewireState as _;

    let holder = LazyHolder {
        lazy: LazyModel::referencing(7),
        lazy_many: LazyCollection::referencing(vec![1, 2]),
    };

    let mut data = Map::new();
    holder.dehydrate_fields(&mut data);

    assert_eq!(data["lazy"], json!(7));
    assert_eq!(data["lazy_many"], json!([1, 2]));

    let meta = data["__meta__"].as_object().expect("metadata");
    assert_eq!(meta["lazy"]["s"], json!("lmdl"));
    assert_eq!(meta["lazy_many"]["s"], json!("lcl"));

    let mut hydrated = LazyHolder::default();
    hydrated.hydrate_fields(&data).expect("the wire form hydrates");

    assert_eq!(hydrated.lazy.key(), Some(&7));
    assert!(hydrated.lazy.get().is_none());
    assert_eq!(hydrated.lazy_many.keys(), &[1, 2]);
    assert!(hydrated.lazy_many.get().is_empty());
}
