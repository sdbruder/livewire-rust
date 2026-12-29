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

#[derive(Debug, Clone, Default, PartialEq)]
struct Stamped {
    value: String,
    class: Option<String>,
}

impl livewire::synthesizers::Synth for Stamped {
    const KEY: &'static str = "stamped";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        Some((
            json!(self.value),
            Map::from_iter([
                ("s".to_owned(), json!("stamped")),
                ("class".to_owned(), json!("server")),
            ]),
        ))
    }

    fn hydrate(value: &Value, meta: Option<&Map<String, Value>>) -> livewire::synthesizers::Result<Self> {
        Ok(Self {
            value: value.as_str().unwrap_or_default().to_owned(),
            class: meta
                .and_then(|meta| meta.get("class"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct StampedForm {
    label: String,
    #[livewire(synth(Stamped))]
    stamp: Stamped,
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Account {
    #[livewire(form)]
    settings: StampedForm,
}

#[livewire::component]
impl Account {}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Wrapper {
    #[livewire(form)]
    stamped: StampedForm,
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Container {
    #[livewire(form)]
    wrapper: Wrapper,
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

#[test]
fn a_form_update_never_lets_the_update_choose_synthesizer_metadata() {
    let mut account = Account {
        settings: StampedForm {
            label: "old".to_owned(),
            stamp: Stamped {
                value: "from-server".to_owned(),
                class: Some("previous".to_owned()),
            },
        },
    };

    account
        .set_field(
            "settings",
            json!({
                "label": "new",
                "stamp": "from-wire",
                "__meta__": { "stamp": { "s": "evil", "class": "attacker" } },
            }),
        )
        .expect("sets the form");

    assert_eq!(account.settings.label, "new");
    assert_eq!(account.settings.stamp.value, "from-wire");
    assert_eq!(
        account.settings.stamp.class.as_deref(),
        Some("server"),
        "the server's metadata wins over the update's"
    );
}

#[test]
fn a_nested_form_path_cannot_replace_the_metadata() {
    use livewire::render::apply_update;

    let mut account = Account {
        settings: StampedForm {
            label: "old".to_owned(),
            stamp: Stamped {
                value: "kept".to_owned(),
                class: Some("previous".to_owned()),
            },
        },
    };
    let fields = <Account as LivewireState>::wire_fields();

    apply_update(
        &mut account,
        fields,
        None,
        "settings.__meta__.stamp",
        json!({ "s": "evil", "class": "attacker" }),
    )
    .expect("updates the meta path");

    assert_eq!(account.settings.stamp.value, "kept");
    assert_eq!(account.settings.stamp.class.as_deref(), Some("server"));

    apply_update(&mut account, fields, None, "settings.stamp", json!("wire-value")).expect("updates the field");

    assert_eq!(account.settings.stamp.value, "wire-value");
    assert_eq!(account.settings.stamp.class.as_deref(), Some("server"));
}

#[test]
fn a_nested_form_update_keeps_the_inner_server_metadata() {
    let mut container = Container {
        wrapper: Wrapper {
            stamped: StampedForm {
                label: "old".to_owned(),
                stamp: Stamped {
                    value: "kept".to_owned(),
                    class: Some("previous".to_owned()),
                },
            },
        },
    };

    container
        .set_field(
            "wrapper",
            json!({
                "stamped": {
                    "label": "inner-new",
                    "stamp": "inner-wire",
                    "__meta__": { "stamp": { "s": "evil", "class": "attacker" } },
                },
            }),
        )
        .expect("sets the nested form");

    assert_eq!(container.wrapper.stamped.label, "inner-new");
    assert_eq!(container.wrapper.stamped.stamp.value, "inner-wire");
    assert_eq!(container.wrapper.stamped.stamp.class.as_deref(), Some("server"));
}
