//! The synthesizers that read and write a field whose wire form differs from its Rust form.
//!
//! Most fields cross the wire as plain JSON, and the derive's own per-field code reads and writes
//! them. A field needs a synthesizer when its JSON form cannot be read back without knowing what it
//! was: a model reference, a paginator, a form object, or a value that carries a type tag.
//!
//! A synthesized field crosses the wire as a two-element tuple, `[value, meta]`, where `meta.s` is
//! the synthesizer's key. The key comes from the checksum-verified snapshot, never from the update
//! the browser sent, and is resolved against the synthesizers the application registered — never
//! against a type named by the input.

use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Why a synthesizer could not read a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SynthError {
    /// The value's shape does not match what the synthesizer reads.
    Corrupt(String),
    /// The value names a synthesizer the application did not register.
    UnknownKey(String),
}

impl SynthError {
    /// A corrupt value, with what was expected instead.
    pub fn corrupt(expected: impl Into<String>) -> Self {
        Self::Corrupt(expected.into())
    }
}

impl fmt::Display for SynthError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Corrupt(message) => formatter.write_str(message),
            Self::UnknownKey(key) => write!(formatter, "Unable to find synthesizer with key: [{key}]"),
        }
    }
}

impl std::error::Error for SynthError {}

/// The result of a synthesizer's read or write.
pub type Result<T, E = SynthError> = std::result::Result<T, E>;

/// A value whose wire form needs a type tag to be read back.
///
/// `#[livewire(synth(path::to::Synth))]` marks a field, and the derive calls the synthesizer before
/// it writes the field and after it reads it.
pub trait Synth: Sized + Send + Sync + 'static {
    /// The key the wire form carries, which the snapshot's metadata names.
    const KEY: &'static str;

    /// The field's wire value and metadata, or `None` when plain JSON reads back without help.
    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)>;

    /// Reads a field back from its wire value and the metadata the snapshot carried.
    ///
    /// # Errors
    ///
    /// Fails when the value cannot be read as this synthesizer's type.
    fn hydrate(value: &Value, meta: Option<&Map<String, Value>>) -> Result<Self>;
}

/// Splits a wire value into the value and the metadata of a synthesized field.
///
/// A value that is not a tuple is returned as it is, with no metadata, which is what a field the
/// snapshot has not seen looks like.
#[must_use]
pub fn split_tuple(value: &Value) -> (Value, Option<Map<String, Value>>) {
    let Value::Array(parts) = value else {
        return (value.clone(), None);
    };

    if parts.len() != 2 {
        return (value.clone(), None);
    }

    let meta = match &parts[1] {
        Value::Object(meta) if meta.contains_key(SYNTH_KEY) => Some(meta.clone()),
        _ => None,
    };

    match meta {
        Some(meta) => (parts[0].clone(), Some(meta)),
        None => (value.clone(), None),
    }
}

/// The metadata key that names the synthesizer.
pub const SYNTH_KEY: &str = "s";

/// A synthesizer that carries its key in the metadata it writes.
pub(crate) fn with_key(key: &'static str, mut meta: Map<String, Value>) -> Map<String, Value> {
    meta.insert(SYNTH_KEY.to_owned(), Value::from(key));
    meta
}

/// Keeps the server's synthesizer metadata when a form object is hydrated from an update.
///
/// A form object crosses as its fields; each synthesized field's metadata names the wire form
/// the server last held. An update may carry a `__meta__` of its own, either as a consolidated
/// object or through a dotted path into `__meta__`; the server's metadata replaces it, and nested
/// form objects recurse. The browser never supplies the type information a synthesizer reads.
pub fn keep_previous_form_meta(previous: &Map<String, Value>, update: &mut Map<String, Value>) {
    match previous.get("__meta__") {
        Some(meta) => {
            update.insert("__meta__".to_owned(), meta.clone());
        }
        None => {
            update.remove("__meta__");
        }
    }

    for (key, previous_value) in previous {
        if key == "__meta__" {
            continue;
        }

        let Some(previous_fields) = form_tuple_fields(previous_value) else {
            continue;
        };

        let Some(update_fields) = update.get_mut(key).and_then(form_update_fields_mut) else {
            continue;
        };

        keep_previous_form_meta(previous_fields, update_fields);
    }
}

/// The fields of a nested form object as the server wrote it: `[fields, {"s":"form"}]`.
fn form_tuple_fields(value: &Value) -> Option<&Map<String, Value>> {
    let Value::Array(parts) = value else {
        return None;
    };
    let (Some(Value::Object(fields)), Some(Value::Object(meta))) = (parts.first(), parts.get(1)) else {
        return None;
    };

    (meta.get(SYNTH_KEY).and_then(Value::as_str) == Some("form")).then_some(fields)
}

/// The fields of a nested form object in an update: the browser sends the fields object, and a
/// raw tuple is accepted the way the form hydrator accepts it.
fn form_update_fields_mut(value: &mut Value) -> Option<&mut Map<String, Value>> {
    match value {
        Value::Object(fields) => Some(fields),
        Value::Array(parts) => {
            let is_form = matches!(
                parts.get(1),
                Some(Value::Object(meta))
                    if meta.get(SYNTH_KEY).and_then(Value::as_str) == Some("form")
            );
            if !is_form {
                return None;
            }

            match parts.first_mut() {
                Some(Value::Object(fields)) => Some(fields),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A form object, tagged so the snapshot names its wire form.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form<T>(pub T);

impl<T> Synth for Form<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    const KEY: &'static str = "form";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        let value = serde_json::to_value(&self.0).ok()?;
        Some((value, with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        serde_json::from_value(value.clone())
            .map(Self)
            .map_err(|error| SynthError::corrupt(format!("a form object: {error}")))
    }
}

/// A page of rows, tagged so the snapshot names its wire form.
///
/// The wrapper holds what the page shows and how many pages exist. The page number stays a
/// component field of its own when the URL carries it, so the browser can move between pages
/// without the wrapper repeating the number.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Paginator<T> {
    /// The rows of the current page.
    pub items: Vec<T>,
    /// The last page that exists.
    pub last_page: i64,
}

impl<T> Synth for Paginator<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    const KEY: &'static str = "pgn";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        let value = serde_json::to_value(self).ok()?;
        Some((value, with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        serde_json::from_value(value.clone())
            .map_err(|error| SynthError::corrupt(format!("a paginator object: {error}")))
    }
}

/// A temporary upload name, tagged as a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct File(pub String);

impl std::fmt::Display for File {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for File {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Synth for File {
    const KEY: &'static str = "fil";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        Some((Value::String(self.0.clone()), with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        value
            .as_str()
            .map(|name| Self(name.to_owned()))
            .ok_or_else(|| SynthError::corrupt("a temporary file name"))
    }
}

/// A value a custom wireable decides how to send and read.
pub trait Wireable: Sized {
    /// The value sent to the browser.
    fn to_livewire(&self) -> Value;
    /// Reads the value the browser sent.
    fn from_livewire(value: Value) -> Result<Self>;
}

/// A wireable value, tagged with the `wrbl` key.
#[derive(Debug, Clone, PartialEq)]
pub struct WireableValue<T>(pub T);

impl<T> Synth for WireableValue<T>
where
    T: Wireable + Send + Sync + 'static,
{
    const KEY: &'static str = "wrbl";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        Some((self.0.to_livewire(), with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        T::from_livewire(value.clone()).map(Self)
    }
}

/// An enum-like value, tagged with the `enm` key.
#[derive(Debug, Clone, PartialEq)]
pub struct Enum<T>(pub T);

impl<T> Synth for Enum<T>
where
    T: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    const KEY: &'static str = "enm";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        let value = serde_json::to_value(&self.0).ok()?;
        Some((value, with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        serde_json::from_value(value.clone())
            .map(Self)
            .map_err(|error| SynthError::corrupt(format!("an enum value: {error}")))
    }
}

/// An array, which crosses the wire as an array.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arr(pub Vec<Value>);

impl Synth for Arr {
    const KEY: &'static str = "arr";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        Some((Value::Array(self.0.clone()), with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        match value {
            Value::Array(values) => Ok(Self(values.clone())),
            _ => Err(SynthError::corrupt("an array")),
        }
    }
}

/// An object, which crosses the wire as an object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Std(pub Map<String, Value>);

impl Synth for Std {
    const KEY: &'static str = "std";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        Some((Value::Object(self.0.clone()), with_key(Self::KEY, Map::new())))
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        match value {
            Value::Object(map) => Ok(Self(map.clone())),
            _ => Err(SynthError::corrupt("an object")),
        }
    }
}

/// A string.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Str(pub String);

impl Synth for Str {
    const KEY: &'static str = "str";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        None
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        value
            .as_str()
            .map(|text| Self(text.to_owned()))
            .ok_or_else(|| SynthError::corrupt("a string"))
    }
}

/// An integer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Int(pub i64);

impl Synth for Int {
    const KEY: &'static str = "int";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        None
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        value
            .as_i64()
            .map(Self)
            .ok_or_else(|| SynthError::corrupt("an integer"))
    }
}

/// A floating point number.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Float(pub f64);

impl Synth for Float {
    const KEY: &'static str = "float";

    fn dehydrate(&self) -> Option<(Value, Map<String, Value>)> {
        None
    }

    fn hydrate(value: &Value, _meta: Option<&Map<String, Value>>) -> Result<Self> {
        value.as_f64().map(Self).ok_or_else(|| SynthError::corrupt("a number"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_synthesized_value_carries_its_key_in_the_metadata() {
        let (value, meta) = Arr(vec![Value::from(1)]).dehydrate().expect("a tuple");

        assert_eq!(value, serde_json::json!([1]));
        assert_eq!(meta[SYNTH_KEY], serde_json::json!("arr"));
    }

    #[test]
    fn a_plain_value_has_no_tuple() {
        assert_eq!(Str("hello".to_owned()).dehydrate(), None);
        assert_eq!(Int(3).dehydrate(), None);
    }

    #[test]
    fn only_a_tuple_with_a_key_is_split() {
        let tuple = serde_json::json!(["value", {"s": "arr"}]);
        let (value, meta) = split_tuple(&tuple);
        assert_eq!(value, serde_json::json!("value"));
        assert_eq!(meta.expect("metadata")[SYNTH_KEY], serde_json::json!("arr"));

        let plain = serde_json::json!(["a", "b"]);
        assert_eq!(split_tuple(&plain), (plain.clone(), None));

        let no_key = serde_json::json!([1, {"x": 1}]);
        assert_eq!(split_tuple(&no_key), (no_key.clone(), None));
    }

    #[test]
    fn a_mismatched_value_is_corrupt_not_a_panic() {
        assert_eq!(
            Arr::hydrate(&serde_json::json!("nope"), None),
            Err(SynthError::corrupt("an array"))
        );
        assert_eq!(
            Int::hydrate(&serde_json::json!(1.5), None),
            Err(SynthError::corrupt("an integer"))
        );
        assert!(Str::hydrate(&serde_json::json!(1), None).is_err());
    }

    #[test]
    fn a_value_round_trips_through_its_synthesizer() {
        let original = Std(Map::from_iter([("a".to_owned(), Value::from(1))]));
        let (value, meta) = original.dehydrate().expect("a tuple");

        assert_eq!(Std::hydrate(&value, Some(&meta)).expect("hydrates"), original);
    }

    #[test]
    fn a_paginator_round_trips_with_its_key() {
        let original = Paginator {
            items: vec![1, 2],
            last_page: 4,
        };
        let (value, meta) = original.dehydrate().expect("a paginator");

        assert_eq!(meta[SYNTH_KEY], serde_json::json!("pgn"));
        assert_eq!(
            Paginator::<i64>::hydrate(&value, Some(&meta)).expect("hydrates"),
            original
        );
    }

    #[test]
    fn a_form_update_keeps_the_server_metadata() {
        let previous = Map::from_iter([
            ("name".to_owned(), serde_json::json!("Ada")),
            (
                "__meta__".to_owned(),
                serde_json::json!({ "stamp": { "s": "wrbl", "class": "server" } }),
            ),
            (
                "nested".to_owned(),
                serde_json::json!([
                    { "__meta__": { "stamp": { "s": "wrbl", "class": "inner-server" } } },
                    { "s": "form" }
                ]),
            ),
        ]);
        let mut update = Map::from_iter([
            ("name".to_owned(), serde_json::json!("Grace")),
            (
                "__meta__".to_owned(),
                serde_json::json!({ "stamp": { "s": "wrbl", "class": "attacker" } }),
            ),
            (
                "nested".to_owned(),
                serde_json::json!({ "__meta__": { "stamp": { "s": "wrbl", "class": "attacker" } } }),
            ),
        ]);

        keep_previous_form_meta(&previous, &mut update);

        assert_eq!(
            update["__meta__"],
            serde_json::json!({ "stamp": { "s": "wrbl", "class": "server" } })
        );
        assert_eq!(
            update["nested"]["__meta__"],
            serde_json::json!({ "stamp": { "s": "wrbl", "class": "inner-server" } })
        );
        assert_eq!(
            update["name"],
            serde_json::json!("Grace"),
            "the fields stay the update's"
        );

        let mut bare = Map::from_iter([("__meta__".to_owned(), serde_json::json!({ "stamp": { "s": "wrbl" } }))]);
        keep_previous_form_meta(&Map::new(), &mut bare);
        assert!(
            bare.get("__meta__").is_none(),
            "no previous metadata removes the forged one"
        );
    }
}

#[cfg(test)]
mod tagged_tests {
    use super::{Enum, File, Form, Synth, Wireable, WireableValue};
    use serde_json::json;

    #[test]
    fn form_file_and_enum_round_trip_with_their_keys() {
        let form = Form(json!({"name": "Ada"}));
        let (value, meta) = form.dehydrate().expect("a form");
        assert_eq!(meta["s"], "form");
        assert_eq!(
            Form::<serde_json::Value>::hydrate(&value, Some(&meta)).expect("form").0,
            form.0
        );

        let file = File("abc.png".to_owned());
        let (value, meta) = file.dehydrate().expect("a file");
        assert_eq!(meta["s"], "fil");
        assert_eq!(File::hydrate(&value, Some(&meta)).expect("file"), file);

        let choice = Enum("ready".to_owned());
        let (value, meta) = choice.dehydrate().expect("an enum");
        assert_eq!(meta["s"], "enm");
        assert_eq!(Enum::<String>::hydrate(&value, Some(&meta)).expect("enum"), choice);
    }

    struct Point {
        x: i32,
        y: i32,
    }

    impl Wireable for Point {
        fn to_livewire(&self) -> serde_json::Value {
            json!({"x": self.x, "y": self.y})
        }

        fn from_livewire(value: serde_json::Value) -> super::Result<Self> {
            Ok(Self {
                x: value["x"].as_i64().unwrap_or_default() as i32,
                y: value["y"].as_i64().unwrap_or_default() as i32,
            })
        }
    }

    #[test]
    fn a_wireable_round_trips_with_the_wrbl_key() {
        let point = WireableValue(Point { x: 1, y: 2 });
        let (value, meta) = point.dehydrate().expect("a wireable");
        assert_eq!(meta["s"], "wrbl");
        let read = WireableValue::<Point>::hydrate(&value, Some(&meta)).expect("wireable");
        assert_eq!(read.0.x, 1);
        assert_eq!(read.0.y, 2);
    }
}
