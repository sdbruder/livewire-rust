//! Form objects: a struct of wire-public fields that crosses the wire as a tagged tuple.
//!
//! The shape is upstream's `FormObjectSynth`: the object of fields and `{"s":"form"}`, so a browser
//! updates `preferences.step` and the component rehydrates the object around it.

use livewire::LivewireComponent;
use livewire::component::LivewireState;
use serde_json::{Map, Value, json};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Preferences {
    step: i64,
    label: Option<String>,
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Contact {
    name: String,
    #[livewire(form)]
    preferences: Preferences,
}

fn dehydrate(component: &impl LivewireState) -> Value {
    let mut data = Map::new();
    component.dehydrate_fields(&mut data);
    Value::Object(data)
}

fn hydrate(component: &mut impl LivewireState, data: &Value) -> livewire::component::Result<()> {
    component.hydrate_fields(data.as_object().expect("an object"))
}

fn preferences(step: i64, label: Option<&str>) -> Preferences {
    Preferences {
        step,
        label: label.map(ToOwned::to_owned),
    }
}

#[test]
fn a_form_object_crosses_the_wire_as_a_tagged_tuple() {
    let contact = Contact {
        name: "Ada".to_owned(),
        preferences: preferences(1, Some("first")),
    };

    assert_eq!(
        dehydrate(&contact),
        json!({
            "name": "Ada",
            "preferences": [{ "step": 1, "label": "first" }, { "s": "form" }],
        })
    );
}

#[test]
fn only_the_fields_present_are_hydrated() {
    let mut contact = Contact {
        name: "Ada".to_owned(),
        preferences: preferences(1, Some("first")),
    };

    hydrate(&mut contact, &json!({ "preferences": { "step": 7 } })).expect("hydrates");

    assert_eq!(contact.name, "Ada", "a field outside the form is untouched");
    assert_eq!(contact.preferences.step, 7);
    assert_eq!(
        contact.preferences.label.as_deref(),
        Some("first"),
        "a missing field keeps its value"
    );
}

#[test]
fn a_consolidated_update_replaces_the_form_from_its_object() {
    let mut contact = Contact::default();

    contact
        .set_field("preferences", json!({ "step": 3, "label": null }))
        .expect("sets the object");

    assert_eq!(contact.preferences.step, 3);
    assert_eq!(contact.preferences.label, None);
}

#[test]
fn a_scalar_cannot_become_a_form_object() {
    let mut contact = Contact::default();

    let error = contact
        .set_field("preferences", json!("nope"))
        .expect_err("a scalar is refused");

    assert!(
        error.to_string().contains("a form object is an object of its fields"),
        "{error}"
    );
}

#[test]
fn a_form_inside_a_form_writes_tagged_tuples() {
    #[derive(Default, LivewireComponent)]
    #[livewire(inline = "<div></div>")]
    struct Advanced {
        audit: bool,
    }

    #[derive(Default, LivewireComponent)]
    #[livewire(inline = "<div></div>")]
    struct Nested {
        #[livewire(form)]
        preferences: Preferences,
        #[livewire(form)]
        advanced: Advanced,
    }

    let mut nested = Nested {
        preferences: preferences(2, None),
        advanced: Advanced { audit: true },
    };

    assert_eq!(
        dehydrate(&nested),
        json!({
            "preferences": [{ "step": 2, "label": null }, { "s": "form" }],
            "advanced": [{ "audit": true }, { "s": "form" }],
        })
    );

    hydrate(&mut nested, &json!({ "advanced": { "audit": false } })).expect("hydrates");
    assert_eq!(nested.preferences.step, 2);
    assert!(!nested.advanced.audit);
}
