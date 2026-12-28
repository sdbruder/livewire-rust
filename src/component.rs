//! The authoring contract: what a component is, what it renders, and how the browser's calls reach
//! it.
//!
//! A component is a Rust struct whose fields are the wire-public state, plus an inherent
//! implementation annotated with [`#[livewire::component]`](macro@livewire::component) that
//! publishes its actions. The derive macro writes [`LivewireState`], so the server never reflects
//! over a type at runtime.

use std::sync::Arc;

use laravel::http::Request;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::error::LivewireError;

/// The result of an operation in this crate.
pub type Result<T, E = LivewireError> = std::result::Result<T, E>;

/// What a component's `render` asks the engine to render.
#[derive(Debug, Clone, PartialEq)]
pub enum ComponentView {
    /// A template found through the view finder, such as `livewire.counter`.
    Named(String),
    /// Markup written in the component module, rendered with `data` on top of the component's
    /// fields.
    Inline {
        /// The template source.
        source: &'static str,
        /// Extra data the source renders with.
        data: Map<String, Value>,
    },
}

impl ComponentView {
    /// The view name, or `inline` for a component that carries its own source.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Named(name) => name,
            Self::Inline { .. } => "inline",
        }
    }
}

/// One action call's parameters, as the browser sent them.
#[derive(Debug, Clone, PartialEq)]
pub enum Params {
    /// Positional parameters, in the order the action declared them.
    List(Vec<Value>),
    /// Named parameters, as `{param: 'value'}` sent them.
    Named(Map<String, Value>),
}

impl Default for Params {
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl Params {
    /// Reads the parameters the browser sent, rejecting anything that is neither a list nor an
    /// object.
    pub fn from_json(value: Value) -> Result<Self> {
        match value {
            Value::Array(list) => Ok(Self::List(list)),
            Value::Object(map) => Ok(Self::Named(map)),
            Value::Null => Ok(Self::List(Vec::new())),
            _ => Err(LivewireError::MalformedPayload(
                "a call's params must be a list or an object".to_owned(),
            )),
        }
    }

    /// The parameter at `index`, or under `name`.
    ///
    /// The macro-generated dispatch reads each declared parameter this way, so a browser that
    /// sends named parameters and one that sends positional ones both reach the same action.
    pub fn arg<T: DeserializeOwned>(&self, name: &str, index: usize) -> Result<T> {
        let value = match self {
            Self::List(list) => list.get(index).cloned(),
            Self::Named(map) => map.get(name).cloned().or_else(|| map.get(&index.to_string()).cloned()),
        };

        match value {
            Some(value) => decode(value, name),
            None => Err(LivewireError::MalformedPayload(format!(
                "the call is missing its parameter [{name}]"
            ))),
        }
    }

    /// The parameter at `index`, or under `name`, or `None` when the browser sent neither, for an
    /// optional parameter.
    pub fn optional<T: DeserializeOwned>(&self, name: &str, index: usize) -> Result<Option<T>> {
        let value = match self {
            Self::List(list) => list.get(index).cloned(),
            Self::Named(map) => map.get(name).cloned().or_else(|| map.get(&index.to_string()).cloned()),
        };

        value.map(|value| decode(value, name)).transpose()
    }

    /// Whether the browser sent no parameters at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::List(list) => list.is_empty(),
            Self::Named(map) => map.is_empty(),
        }
    }

    /// Decodes the whole parameter list into `T`, for actions that take one struct.
    pub fn decode<T: DeserializeOwned>(self) -> Result<T> {
        let value = match self {
            Self::List(list) => Value::Array(list),
            Self::Named(map) => Value::Object(map),
        };

        decode(value, "params")
    }
}

/// Decodes one wire value into the parameter's Rust type.
fn decode<T: DeserializeOwned>(value: Value, name: &str) -> Result<T> {
    serde_json::from_value(value)
        .map_err(|error| LivewireError::MalformedPayload(format!("the parameter [{name}] can't be decoded: {error}")))
}

/// One action call, as the browser sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The method the browser called.
    pub method: String,
    /// The call's parameters.
    pub params: Params,
    /// Per-call metadata, such as the island the call came from.
    pub metadata: Map<String, Value>,
}

impl Call {
    /// Whether the call is one of the refresh-only signals the client sends, which do not name a
    /// method of the component.
    #[must_use]
    pub fn is_signal(&self) -> bool {
        matches!(
            self.method.as_str(),
            "$refresh" | "$commit" | "$set" | "$sync" | "__dispatch" | "__lazyLoad" | "__lazyLoadIsland"
        )
    }
}

/// The context one lifecycle hook or action receives.
#[derive(Debug, Clone)]
pub struct ComponentContext {
    /// The component's instance ID.
    pub id: String,
    /// The component's registered name, such as `counter`.
    pub name: String,
    /// Whether this render is the component's first.
    pub mounting: bool,
    /// Metadata the browser sent with the call, such as `island` or `async`.
    pub request_metadata: Map<String, Value>,
    /// Effects the component adds during this request.
    pub effects: Map<String, Value>,
    /// Memo entries the component adds during this request.
    pub memo: Map<String, Value>,
    /// The browser's request, so an action can read the signed-in user, run a policy, or use a
    /// service without the framework cloning the request per component.
    pub request: Option<Arc<Request>>,
    /// The application's registry, so a registered gate can be looked up without the container.
    pub registry: Option<Arc<crate::registry::ComponentRegistry>>,
    /// The frames an action streamed, in the order it wrote them.
    pub streamed: Vec<Value>,
}

/// Reads a browser-sent value into a field's type, accepting the strings form inputs send.
///
/// `wire:model` sends `"4"` for a number field and `""` for an emptied one; a snapshot this crate
/// wrote carries real JSON types. Both reach here, so a value that is already the field's type is
/// read as it is, and a string is read as JSON text, with the empty string as `null`.
///
/// # Errors
///
/// Returns the decoder's error when neither reading fits the type.
pub fn coerce<T: DeserializeOwned>(value: &Value) -> std::result::Result<T, serde_json::Error> {
    match serde_json::from_value::<T>(value.clone()) {
        Ok(value) => Ok(value),
        Err(error) => {
            let Some(text) = value.as_str() else {
                return Err(error);
            };

            if text.is_empty() {
                return serde_json::from_value(Value::Null);
            }

            serde_json::from_str::<T>(text.trim())
        }
    }
}

impl ComponentContext {
    /// The locale this request renders with.
    #[must_use]
    pub fn locale(&self) -> Option<String> {
        crate::context::LivewireRequest::current().and_then(|request| request.locale())
    }

    /// Whether the application opted into direct legacy model fields.
    #[must_use]
    pub fn legacy_model_binding(&self) -> bool {
        self.registry
            .as_ref()
            .is_some_and(|registry| registry.config().legacy_model_binding)
    }

    /// Sets the locale for this request and the snapshot's next one.
    pub fn set_locale(&mut self, locale: impl Into<String>) {
        let locale = locale.into();
        if let Some(request) = crate::context::LivewireRequest::current() {
            request.set_locale(locale.clone());
        }
        self.memo.insert("locale".to_owned(), Value::from(locale));
    }
    /// A context for a component that is mounting, in a request that has `request`.
    #[must_use]
    pub fn mounting(id: impl Into<String>, name: impl Into<String>, request: Option<Arc<Request>>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mounting: true,
            request_metadata: Map::new(),
            effects: Map::new(),
            memo: Map::new(),
            request,
            registry: None,
            streamed: Vec::new(),
        }
    }

    /// Attaches the application's registry, so a `gate(..)` policy can find its check.
    #[must_use]
    pub fn with_registry(mut self, registry: Arc<crate::registry::ComponentRegistry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// A context for a component that is updating.
    #[must_use]
    pub fn updating(id: impl Into<String>, name: impl Into<String>, request: Option<Arc<Request>>) -> Self {
        Self {
            mounting: false,
            ..Self::mounting(id, name, request)
        }
    }

    /// Runs the component's declared rules against its current state.
    ///
    /// Every failing field's first message is recorded in the snapshot's `memo.errors`, which the
    /// browser's `$errors` reads, and the whole set comes back in [`LivewireError::ValidationFailed`]
    /// so the caller can answer without an HTTP failure.
    ///
    /// # Errors
    ///
    /// Returns [`LivewireError::ValidationFailed`] when a rule rejects a field, and the framework's
    /// own error when a rule could not run at all, such as a check that needs the database.
    pub async fn validate(&mut self, component: &dyn Component) -> Result<()> {
        let mut data = Map::new();
        component.dehydrate_fields(&mut data);

        let rules = component.validation_rules();

        match rules.validate(&data).await {
            Ok(()) => Ok(()),
            Err(laravel::validation::ValidationError::Invalid(invalid)) => {
                let errors = serde_json::to_value(&invalid)
                    .ok()
                    .and_then(|value| value.as_object().cloned())
                    .unwrap_or_default();

                for (field, messages) in &errors {
                    let message = messages
                        .as_array()
                        .and_then(|messages| messages.first())
                        .and_then(Value::as_str)
                        .unwrap_or_default();

                    self.add_error(field.clone(), message);
                }

                Err(LivewireError::ValidationFailed { errors })
            }
            Err(laravel::validation::ValidationError::Failed(error)) => Err(LivewireError::MalformedPayload(format!(
                "a validation rule could not run: {error}"
            ))),
        }
    }

    /// Records a validation error for `field`, which the browser reads from the snapshot's
    /// `memo.errors` and shows through `$errors`.
    pub fn add_error(&mut self, field: impl Into<String>, message: impl Into<String>) {
        let request = crate::context::LivewireRequest::current().unwrap_or_default();
        let id = self.id.clone();
        let field = field.into();
        // The client's `$errors.first(field)` reads `messages[0]`, so each field maps to a list of
        // messages, as upstream sends it.
        let messages = Value::Array(vec![Value::from(message.into())]);

        request.change(&id, |state| {
            state.errors.insert(field, messages);
        });
    }

    /// Sends `content` to the element marked `wire:stream="name"`, as the action runs.
    ///
    /// The browser appends it as the frame arrives, so a long action can show progress; the
    /// ordinary response follows the frames.
    pub fn stream(&mut self, name: impl Into<String>, content: impl Into<String>) {
        self.stream_directive(name.into(), content.into(), false);
    }

    /// Streams content into a `wire:stream` name, replacing its contents.
    pub fn stream_replace(&mut self, name: impl Into<String>, content: impl Into<String>) {
        self.stream_directive(name.into(), content.into(), true);
    }

    /// Streams content into the element matching `selector`.
    pub fn stream_element(&mut self, selector: impl Into<String>, content: impl Into<String>, replace: bool) {
        self.stream_frame("element", None, Some(selector.into()), None, content.into(), replace);
    }

    /// Streams content into the element marked with `wire:ref`.
    pub fn stream_ref(&mut self, reference: impl Into<String>, content: impl Into<String>, replace: bool) {
        self.stream_frame("ref", None, None, Some(reference.into()), content.into(), replace);
    }

    fn stream_directive(&mut self, name: String, content: String, replace: bool) {
        self.stream_frame("directive", Some(name), None, None, content, replace);
    }

    fn stream_frame(
        &mut self,
        frame_type: &str,
        name: Option<String>,
        el: Option<String>,
        reference: Option<String>,
        content: String,
        replace: bool,
    ) {
        let mut body = Map::from_iter([
            ("id".to_owned(), Value::from(self.id.clone())),
            ("type".to_owned(), Value::from(frame_type)),
            ("content".to_owned(), Value::from(content)),
            (
                "mode".to_owned(),
                Value::from(if replace { "replace" } else { "default" }),
            ),
        ]);
        if let Some(name) = name {
            body.insert("name".to_owned(), Value::from(name));
        }
        if let Some(el) = el {
            body.insert("el".to_owned(), Value::from(el));
        }
        if let Some(reference) = reference {
            body.insert("ref".to_owned(), Value::from(reference));
        }

        let frame = Value::Object(Map::from_iter([
            ("stream".to_owned(), Value::Bool(true)),
            ("body".to_owned(), Value::Object(body)),
            ("endStream".to_owned(), Value::Bool(true)),
        ]));

        // The handler's response body reads this sink while the action runs, so a long action's
        // frames reach the browser before it finishes. Without a sink (a mount or a unit test),
        // the frame is only recorded for the final response.
        if let Some(request) = crate::context::LivewireRequest::current() {
            request.emit_stream(frame.clone());
        }

        self.streamed.push(frame);
    }

    /// Adds `value` under `name`, replacing any value already there.
    pub fn add_effect(&mut self, name: &str, value: Value) {
        self.effects.insert(name.to_owned(), value);
    }

    /// Queues a JavaScript expression the browser evaluates once the answer morphed.
    ///
    /// The client reads `effects.xjs` as a list of `{expression, params}` entries, so a second
    /// call appends instead of replacing what the first one asked for.
    pub fn xjs(&mut self, expression: impl Into<String>) {
        self.push_effect(
            "xjs",
            serde_json::json!({"expression": expression.into(), "params": {}}),
        );
    }

    /// Adds `value` to the list under `name`, keeping a list that is already there.
    pub fn push_effect(&mut self, name: &str, value: Value) {
        match self.effects.get_mut(name) {
            Some(Value::Array(values)) => values.push(value),
            Some(existing) => {
                let first = std::mem::replace(existing, Value::Array(Vec::new()));
                if let Some(Value::Array(values)) = self.effects.get_mut(name) {
                    values.push(first);
                    values.push(value);
                }
            }
            None => {
                self.effects.insert(name.to_owned(), Value::Array(vec![value]));
            }
        }
    }

    /// Adds a memo entry.
    pub fn add_memo(&mut self, key: &str, value: Value) {
        self.memo.insert(key.to_owned(), value);
    }

    /// Sends `content` to the browser as a file, instead of replacing the component's markup.
    ///
    /// The response carries the file base64-encoded in the `download` effect, which the runtime
    /// turns into a save dialog; the component renders nothing.
    pub fn download(&mut self, name: impl Into<String>, content: impl AsRef<[u8]>, content_type: impl Into<String>) {
        use base64::Engine as _;

        self.add_effect(
            "download",
            serde_json::json!({
                "name": name.into(),
                "content": base64::engine::general_purpose::STANDARD.encode(content.as_ref()),
                "contentType": content_type.into(),
            }),
        );
        self.add_effect("skipRender", Value::Bool(true));
    }

    /// The browser's request, or `None` when the component rendered outside a request.
    #[must_use]
    pub fn request(&self) -> Option<&Request> {
        self.request.as_deref()
    }

    /// The signed-in user of the browser's request.
    ///
    /// # Errors
    ///
    /// Fails when the component rendered outside a request.
    pub async fn user<U: laravel::auth::Authenticatable>(&self) -> Result<Option<U>> {
        let Some(request) = self.request() else {
            return Err(LivewireError::MalformedPayload(
                "the component has no request, so it has no user".to_owned(),
            ));
        };

        request
            .user()
            .await
            .map_err(|error| LivewireError::MalformedPayload(format!("the request's user can't be read: {error}")))
    }
}

/// One wire-public field's rules, generated by the derive in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireField {
    /// The field's name on the wire.
    pub name: &'static str,
    /// Whether the browser may change the field at all.
    pub locked: bool,
    /// Whether a parent component may bind the field with `wire:model`.
    pub modelable: bool,
    /// Whether the field resets the component when its parent changes it.
    pub reactive: bool,
    /// The query string binding of a `#[livewire(url)]` field.
    pub url: Option<UrlBinding>,
    /// The session binding of a `#[livewire(session)]` field.
    pub session: Option<SessionBinding>,
    /// The synthesizer that reads and writes the field, when it needs one.
    pub synth: Option<&'static str>,
    /// The validation rules the field declares, in the framework's rule syntax.
    pub rules: &'static [&'static str],
    /// The Rust type the field declares, for diagnostics and the testing helpers.
    pub type_name: &'static str,
}

/// How a field follows the page's query string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UrlBinding {
    /// The query string key, which defaults to the field name.
    pub as_name: Option<&'static str>,
    /// Whether a change pushes a history entry or replaces the current one.
    pub push: bool,
    /// Whether the key stays in the query string when the field is at its default.
    pub always_show: bool,
    /// Keys to leave out of the generated query string.
    pub except: &'static str,
}

/// How a field persists in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionBinding {
    /// The session key, or `None` for the key derived from the component and field names.
    pub key: Option<&'static str>,
}

/// The wire-public state of a component, generated by `#[derive(LivewireComponent)]`.
///
/// The derive writes one arm per field in declaration order, so the server never reflects over a
/// type at runtime and skipped fields never touch the wire.
pub trait LivewireState: Send + Sync + 'static {
    /// The wire-public fields, in declaration order.
    fn wire_fields() -> &'static [WireField]
    where
        Self: Sized;

    /// The component's name, which the registry replaces with the name the application registered
    /// and which diagnostics use until then.
    fn component_name() -> &'static str
    where
        Self: Sized,
    {
        std::any::type_name::<Self>()
    }

    /// Writes the wire-public fields into `data`, in declaration order.
    fn dehydrate_fields(&self, data: &mut Map<String, Value>);

    /// Reads the fields present in `data`. A field that is absent keeps its default.
    ///
    /// # Errors
    ///
    /// Fails when a present value cannot be hydrated into its field.
    fn hydrate_fields(&mut self, data: &Map<String, Value>) -> Result<()>;

    /// Sets one wire-public field, without interpreting dots in its name.
    ///
    /// # Errors
    ///
    /// Fails when the field is not wire-public, or when the value cannot be assigned.
    fn set_field(&mut self, field: &str, value: Value) -> Result<()>;

    /// Sets one field from a query-string value, reading it as the declared type without the
    /// wire coercion that turns an empty string into `None`.
    ///
    /// # Errors
    ///
    /// Fails when the field is not wire-public, or when the value cannot be read as its type.
    fn set_query_field(&mut self, field: &str, value: Value) -> Result<()> {
        self.set_field(field, value)
    }

    /// The values a template reads, which are the fields as they cross the wire unless the
    /// component shows more.
    ///
    /// The derive overrides this for `#[livewire(model)]` fields: the view reads the fetched row,
    /// while the snapshot keeps only the reference.
    fn render_values(&self, data: &mut Map<String, Value>) {
        self.dehydrate_fields(data);
    }

    /// The view the component renders by default.
    fn default_view(&self) -> ComponentView;

    /// The rules the component's fields declare, ready to run against its own state.
    ///
    /// The derive generates this from `#[livewire(validate(..))]`; a component without those
    /// returns an empty set.
    fn validation_rules(&self) -> laravel::validation::Rules {
        laravel::validation::Rules::new()
    }
}

/// The options a class-level `#[component(..)]` attribute declares.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClassOptions {
    /// The layout a page component renders inside, or `None` for the configured default.
    pub layout: Option<&'static str>,
    /// The page title a page component sets.
    pub title: Option<&'static str>,
    /// Whether the macro publishes the `WithPagination` actions.
    pub paginate: bool,
    /// The Alpine transition the component's updates use.
    pub transition: Option<&'static str>,
    /// Whether the component renders a placeholder first and loads itself afterwards.
    pub lazy: bool,
    /// Whether the component loads itself after the page has loaded.
    pub defer: bool,
    /// Whether the component's requests skip the components around it.
    pub isolate: bool,
}

/// A listener or dispatch a component declares statically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Listener {
    /// The event name. A `{placeholder}` is filled from the component's state.
    pub event: &'static str,
    /// The method that runs, when the listener does not run the method of the same name.
    pub method: Option<&'static str>,
}

/// What an action's return value means to the response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionResultKind {
    /// The action's return value is ignored.
    #[default]
    Ignored,
    /// The action's return value is a `returns` effect, which the browser's promise resolves with.
    Returned,
    /// The action answers with JSON instead of new HTML, and its return value is the body.
    Json,
}

/// A component: wire-public state plus the lifecycle the server runs around it.
///
/// Every method has a default, so a component implements only the hooks it needs. The derive and
/// [`#[livewire::component]`](macro@livewire::component) generate the state methods and the action
/// dispatch; an inherent method is reachable from the browser only when it appears in the annotated
/// implementation.
#[async_trait::async_trait]
pub trait Component: LivewireState {
    /// Runs before the component mounts or hydrates, on every request.
    fn boot(&mut self) -> Result<()> {
        Ok(())
    }

    /// Runs after `boot`, before the component mounts or hydrates.
    fn initialize(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;
        Ok(())
    }

    /// Runs when the component first appears on the page.
    ///
    /// # Errors
    ///
    /// Fails when the props cannot be read into the component's fields.
    fn mount(&mut self, params: Params, context: &mut ComponentContext) -> Result<()> {
        let _ = (params, context);
        Ok(())
    }

    /// Runs after the component mounted, on its first request.
    fn booted(&mut self) -> Result<()> {
        Ok(())
    }

    /// Runs when a later request rebuilds the component from its snapshot.
    fn hydrate(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;
        Ok(())
    }

    /// Produces the component's markup.
    ///
    /// # Errors
    ///
    /// Fails when the component cannot name its view or its data.
    fn render(&self) -> Result<ComponentView> {
        Ok(self.default_view())
    }

    /// Streams one island's fragment while the action runs, so the browser can show it before the
    /// action's final response.
    ///
    /// `mode` is `morph`, `append`, or `prepend`, as `wire:island` takes it.
    ///
    /// # Errors
    ///
    /// Fails when the component's view cannot be rendered.
    fn stream_island(&mut self, context: &mut ComponentContext, name: &str, mode: &str) -> Result<()> {
        let view = self.render()?;
        let Some(registry) = context.registry.clone() else {
            return Ok(());
        };
        let Some(request) = crate::context::LivewireRequest::current() else {
            return Ok(());
        };

        let mut data = Map::new();
        if let Some(locale) = request.locale() {
            data.insert("locale".to_owned(), Value::from(locale));
        }
        self.render_values(&mut data);
        data.remove("__meta__");
        data.extend(self.computed_values(&context.id));

        request.change(&context.id, |state| {
            state.island_targets = vec![crate::context::IslandTarget {
                name: name.to_owned(),
                mode: mode.to_owned(),
                with: Map::new(),
            }];
            state.island_phase = crate::context::IslandPhase::Island;
            state.island_rendered = false;
        });

        let html = {
            let _rendering = request.push_rendering(&context.id);
            crate::render::render_view(&registry, &view, data)?
        };

        // The action's own response must still render the whole component, not the island.
        request.change(&context.id, |state| {
            state.island_targets.clear();
            state.island_phase = crate::context::IslandPhase::Update;
        });

        let frame = serde_json::json!({
            "stream": true,
            "body": {
                "id": context.id,
                "type": "island",
                "islandFragment": html,
            },
            "endStream": true,
        });

        request.emit_stream(frame.clone());
        context.streamed.push(frame);

        Ok(())
    }

    /// Runs before the snapshot is written.
    fn dehydrate(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;
        Ok(())
    }

    /// Runs after the response is built, when the component instance is dropped.
    fn destroy(&mut self) {}

    /// The locale this request renders with.
    fn locale(&self) -> Option<String> {
        crate::context::LivewireRequest::current().and_then(|request| request.locale())
    }

    /// Sets the locale for this request; the value is stored in the memo for the next one.
    fn set_locale(&mut self, locale: String) {
        if let Some(request) = crate::context::LivewireRequest::current() {
            request.set_locale(locale);
        }
    }

    /// Marks the page uncacheable, so the browser's back button cannot show stale state.
    fn disable_back_button_cache(&mut self) {
        if let Some(request) = crate::context::LivewireRequest::current() {
            request.disable_back_button_cache();
        }
    }

    /// Re-enables the page cache after [`Self::disable_back_button_cache`].
    fn enable_back_button_cache(&mut self) {
        if let Some(request) = crate::context::LivewireRequest::current() {
            request.enable_back_button_cache();
        }
    }

    /// Runs before an update assigns `property`.
    fn updating(&mut self, property: &str, value: &Value, context: &mut ComponentContext) -> Result<()> {
        let _ = (property, value, context);
        Ok(())
    }

    /// Runs after every update of a batch is assigned.
    fn updated(&mut self, property: &str, context: &mut ComponentContext) -> Result<()> {
        let _ = (property, context);
        Ok(())
    }

    /// Runs one action the browser called.
    ///
    /// # Errors
    ///
    /// Fails when the method is unknown, its parameters do not decode, or the action fails.
    async fn call(&mut self, call: Call, context: &mut ComponentContext) -> Result<Option<Value>>;

    /// Whether the browser may run `method`, which an action's `authorize` path decides.
    ///
    /// # Errors
    ///
    /// Fails when the policy itself cannot run.
    async fn authorize(&mut self, method: &str, context: &ComponentContext) -> Result<bool> {
        let _ = (method, context);
        Ok(true)
    }

    /// Fetches the model references this component holds, before the hooks, the actions, and the
    /// render read them.
    ///
    /// The derive generates this for `#[livewire(model)]` fields; a component without one keeps the
    /// default, which resolves nothing.
    async fn hydrate_models(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;

        Ok(())
    }

    /// Fetches legacy direct model fields before the synchronous hydration hook runs.
    async fn hydrate_legacy_models(&mut self, data: &Map<String, Value>, context: &mut ComponentContext) -> Result<()> {
        let _ = (data, context);

        Ok(())
    }

    /// Resolves state the renderer reads, after the actions ran and before the template is hit.
    ///
    /// The derive generates this for computed properties with `cache` or `persist`, reading their
    /// stored value before the render computes one. The default resolves nothing.
    async fn resolve_state(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;

        Ok(())
    }

    /// Persists state after the render, before the snapshot is written.
    ///
    /// The derive generates this for computed properties with `cache` or `persist`, writing the
    /// value the render computed. The default persists nothing.
    async fn persist_state(&mut self, context: &mut ComponentContext) -> Result<()> {
        let _ = context;

        Ok(())
    }

    /// The token a redeployment changes, so a stale browser page is asked to reload.
    fn release_token(&self) -> &'static str {
        "a"
    }

    /// The events the component listens to.
    fn listeners(&self) -> &'static [Listener] {
        &[]
    }

    /// The events the component dispatches when it mounts.
    fn dispatches(&self) -> &'static [Listener] {
        &[]
    }

    /// Runs when an action failed, before the failure becomes a response.
    fn exception(&mut self, error: &LivewireError, context: &mut ComponentContext) {
        let _ = (error, context);
    }

    /// Whether an action's return value becomes a `returns` effect or JSON.
    fn action_result_kind(&self, method: &str) -> ActionResultKind {
        let _ = method;
        ActionResultKind::Ignored
    }

    /// The options the component's class-level attribute declared.
    fn class_options(&self) -> ClassOptions {
        ClassOptions::default()
    }

    /// The actions the browser sends ahead of the others.
    fn async_methods(&self) -> &'static [&'static str] {
        &[]
    }

    /// The actions that answer with JSON instead of new markup.
    fn json_methods(&self) -> &'static [&'static str] {
        &[]
    }

    /// The component's computed properties, which its template reads like fields.
    ///
    /// A computed property is memoized for the rest of the request, so a template that prints it
    /// twice computes it once.
    fn computed_values(&self, id: &str) -> Map<String, Value> {
        let _ = id;
        Map::new()
    }
}

/// Turns `postEditor` into `postEditor`, which is how a browser-written prop name reaches a field.
///
/// The macro-generated mount matches a kebab-case prop such as `post-id` to the field `post_id` and
/// to the camel-case name, as upstream's `separateParamsAndAttributes` does.
#[must_use]
pub fn camel_case(name: &str) -> String {
    if !name.contains('-') {
        return name.to_owned();
    }

    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for character in name.chars() {
        if character == '-' {
            upper = true;
        } else if upper {
            out.extend(character.to_uppercase());
            upper = false;
        } else {
            out.push(character);
        }
    }
    out
}

/// Serializes a field for the wire, normalizing negative zero so that snapshots stay stable.
#[must_use]
pub fn to_wire<T: serde::Serialize>(value: &T) -> Value {
    let mut value = serde_json::to_value(value).unwrap_or(Value::Null);
    normalize(&mut value);
    value
}

/// Replaces `-0.0` with `0.0` wherever it appears in a wire value.
fn normalize(value: &mut Value) {
    match value {
        Value::Number(number) => {
            if number
                .as_f64()
                .is_some_and(|float| float == 0.0 && float.is_sign_negative())
            {
                *number = serde_json::Number::from(0);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(normalize),
        Value::Object(map) => map.values_mut().for_each(normalize),
        _ => {}
    }
}

/// Reads a scalar out of a wire map by dot path, as a session key's `{placeholder}` needs it.
#[must_use]
pub fn lookup_scalar(data: &Map<String, Value>, path: &str) -> Option<String> {
    let mut current = data;
    let mut segments = path.split('.').peekable();

    while let Some(segment) = segments.next() {
        let value = current.get(segment)?;

        if segments.peek().is_none() {
            return match value {
                Value::String(text) => Some(text.clone()),
                Value::Number(number) => Some(number.to_string()),
                Value::Bool(flag) => Some(flag.to_string()),
                _ => None,
            };
        }

        current = value.as_object()?;
    }

    None
}

#[cfg(test)]
mod derive_tests {
    use super::*;
    use crate::{LivewireComponent, component};

    #[derive(Default, LivewireComponent)]
    #[livewire(view = "livewire.counter")]
    struct Counter {
        count: i32,
        #[livewire(locked)]
        id: String,
        #[livewire(session(key = "counter-step"))]
        step: i32,
        #[livewire(validate(required, max_length(255)))]
        label: Option<String>,
        #[livewire(skip)]
        cache: Vec<String>,
    }

    #[component]
    impl Counter {
        pub fn mount(&mut self, count: Option<i32>) {
            self.count = count.unwrap_or(7);
            self.id = "fixed".to_owned();
        }

        pub fn increment(&mut self, by: i32) {
            self.count += by;
        }

        pub fn describe(&mut self) -> String {
            format!("count={}", self.count)
        }

        pub fn fail(&mut self) -> Result<(), LivewireError> {
            Err(LivewireError::MalformedPayload("the action failed".to_owned()))
        }

        #[livewire(renderless)]
        pub fn quietly(&mut self) {}

        #[livewire(json)]
        pub fn as_json(&mut self) -> serde_json::Value {
            serde_json::json!({"ok": true})
        }

        #[livewire(on = "refresh-counter")]
        pub fn refreshed(&mut self) {}
    }

    fn context() -> ComponentContext {
        ComponentContext::mounting("abc", "counter", None)
    }

    #[test]
    fn the_derive_lists_the_wire_public_fields_in_declaration_order() {
        let fields = Counter::wire_fields();

        assert_eq!(
            fields.iter().map(|field| field.name).collect::<Vec<_>>(),
            ["count", "id", "step", "label"]
        );
        assert!(
            fields
                .iter()
                .find(|field| field.name == "id")
                .is_some_and(|field| field.locked)
        );
        assert_eq!(
            fields
                .iter()
                .find(|field| field.name == "step")
                .and_then(|field| field.session)
                .and_then(|session| session.key),
            Some("counter-step")
        );
        assert_eq!(
            fields
                .iter()
                .find(|field| field.name == "label")
                .map(|field| field.rules),
            Some(&["required", "max_length(255)"][..])
        );
    }

    #[test]
    fn a_mount_prop_reaches_its_field_and_the_hook_runs() {
        let mut counter = Counter::default();
        let mut context = context();

        Component::mount(
            &mut counter,
            Params::Named(Map::from_iter([("count".to_owned(), Value::from(3))])),
            &mut context,
        )
        .expect("mounts");

        // The hook saw the prop and overrode it, and set the locked field.
        assert_eq!(counter.count, 3);
        assert_eq!(counter.id, "fixed");
    }

    #[test]
    fn a_missing_optional_mount_prop_uses_the_default() {
        let mut counter = Counter::default();

        Component::mount(&mut counter, Params::default(), &mut context()).expect("mounts");

        assert_eq!(counter.count, 7);
    }

    #[test]
    fn a_form_string_reads_into_a_typed_field() {
        use super::coerce;

        assert_eq!(coerce::<i32>(&Value::from("4")).expect("a numeral"), 4);
        assert_eq!(coerce::<i32>(&Value::from(4)).expect("real JSON"), 4);
        assert!(coerce::<bool>(&Value::from("true")).expect("a boolean"));
        assert_eq!(coerce::<Option<i32>>(&Value::from("")).expect("an emptied field"), None);
        assert_eq!(coerce::<String>(&Value::from("plain")).expect("text"), "plain");
        assert!(coerce::<i32>(&Value::from("not a number")).is_err());
    }

    #[test]
    fn the_state_round_trips_without_the_skipped_field() {
        let mut counter = Counter {
            count: 4,
            id: "fixed".to_owned(),
            step: 2,
            label: Some("hi".to_owned()),
            cache: vec!["not on the wire".to_owned()],
        };
        counter.cache.push("still not".to_owned());

        let mut data = Map::new();
        counter.dehydrate_fields(&mut data);

        assert!(!data.contains_key("cache"));
        assert_eq!(data["count"], serde_json::json!(4));

        let mut restored = Counter::default();
        restored.cache.push("kept".to_owned());
        restored.hydrate_fields(&data).expect("hydrates");

        assert_eq!(restored.count, 4);
        assert_eq!(restored.label.as_deref(), Some("hi"));
        // A skipped field never crosses the wire, so the restored instance keeps its own value.
        assert_eq!(restored.cache, ["kept".to_owned()]);
    }

    #[test]
    fn a_locked_field_rejects_updates_but_hydrates() {
        let mut counter = Counter::default();
        counter
            .hydrate_fields(&Map::from_iter([("id".to_owned(), Value::from("from-snapshot"))]))
            .expect("hydrates");
        assert_eq!(counter.id, "from-snapshot");

        let error = counter.set_field("id", Value::from("hacked")).expect_err("locked");
        assert!(matches!(error, LivewireError::LockedProperty { .. }));
    }

    #[test]
    fn an_unknown_field_is_reported() {
        let mut counter = Counter::default();

        let error = counter.set_field("nope", Value::from(1)).expect_err("unknown");

        assert!(matches!(error, LivewireError::UnknownProperty { .. }));
        assert!(error.to_string().contains("[$nope]"));
    }

    #[test]
    fn an_action_decodes_its_typed_parameters() {
        let mut counter = Counter::default();

        let value = futures_util::FutureExt::now_or_never(Component::call(
            &mut counter,
            Call {
                method: "increment".to_owned(),
                params: Params::List(vec![Value::from(5)]),
                metadata: Map::new(),
            },
            &mut context(),
        ))
        .expect("the action future is ready")
        .expect("the action runs");

        assert_eq!(value, None);
        assert_eq!(counter.count, 5);
    }

    #[test]
    fn a_returning_action_becomes_a_returns_value() {
        let mut counter = Counter {
            count: 2,
            ..Counter::default()
        };

        let value = futures_util::FutureExt::now_or_never(Component::call(
            &mut counter,
            Call {
                method: "describe".to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            },
            &mut context(),
        ))
        .expect("ready")
        .expect("runs");

        assert_eq!(value, Some(serde_json::json!("count=2")));
    }

    #[test]
    fn a_failing_action_propagates_its_error() {
        let mut counter = Counter::default();

        let error = futures_util::FutureExt::now_or_never(Component::call(
            &mut counter,
            Call {
                method: "fail".to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            },
            &mut context(),
        ))
        .expect("ready")
        .expect_err("fails");

        assert!(error.to_string().contains("the action failed"));
    }

    #[test]
    fn an_unknown_action_is_a_419_error() {
        let mut counter = Counter::default();

        let error = futures_util::FutureExt::now_or_never(Component::call(
            &mut counter,
            Call {
                method: "deleteEverything".to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            },
            &mut context(),
        ))
        .expect("ready")
        .expect_err("unknown method");

        assert!(matches!(error, LivewireError::MethodNotFound { .. }));
        assert_eq!(error.status().as_u16(), 419);
    }

    #[test]
    fn the_refresh_signals_do_nothing() {
        let mut counter = Counter::default();

        for method in ["$refresh", "$commit", "$sync"] {
            let value = futures_util::FutureExt::now_or_never(Component::call(
                &mut counter,
                Call {
                    method: method.to_owned(),
                    params: Params::default(),
                    metadata: Map::new(),
                },
                &mut context(),
            ))
            .expect("ready")
            .expect("runs");
            assert_eq!(value, None, "{method}");
        }
    }

    #[test]
    fn action_options_reach_the_response() {
        let counter = Counter::default();

        assert_eq!(counter.action_result_kind("as_json"), ActionResultKind::Json);
        assert_eq!(counter.action_result_kind("increment"), ActionResultKind::Ignored);

        let listeners = Component::listeners(&counter);
        assert_eq!(listeners.len(), 1);
        assert_eq!(listeners[0].event, "refresh-counter");
        assert_eq!(listeners[0].method, Some("refreshed"));
    }

    #[test]
    fn a_renderless_action_asks_for_no_html() {
        let mut counter = Counter::default();
        let mut context = context();

        futures_util::FutureExt::now_or_never(Component::call(
            &mut counter,
            Call {
                method: "quietly".to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            },
            &mut context,
        ))
        .expect("ready")
        .expect("runs");

        assert_eq!(context.effects["skipRender"], serde_json::json!(true));
    }

    #[test]
    fn the_default_view_comes_from_the_struct_attribute() {
        assert_eq!(
            Counter::default().default_view(),
            ComponentView::Named("livewire.counter".to_owned())
        );
    }

    #[test]
    fn a_computed_property_reaches_the_template_and_is_not_an_action() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static CALLS: AtomicUsize = AtomicUsize::new(0);

        #[derive(Default, LivewireComponent)]
        #[livewire(inline = "<div>{{ doubled }}</div>")]
        struct Totals {
            count: i32,
        }

        #[component]
        impl Totals {
            #[livewire(computed)]
            pub fn doubled(&self) -> i32 {
                CALLS.fetch_add(1, Ordering::SeqCst);
                self.count * 2
            }
        }

        let totals = Totals { count: 4 };

        assert_eq!(
            Component::computed_values(&totals, "id")["doubled"],
            serde_json::json!(8)
        );

        // A computed property is read by the template, never dispatched by the browser.
        let error = futures_util::FutureExt::now_or_never(Component::call(
            &mut Totals::default(),
            Call {
                method: "doubled".to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            },
            &mut context(),
        ))
        .expect("ready")
        .expect_err("not an action");

        assert!(matches!(error, LivewireError::MethodNotFound { .. }));
    }

    #[test]
    fn a_negative_zero_is_normalized_on_the_wire() {
        assert_eq!(to_wire(&-0.0f64), serde_json::json!(0));
        assert_eq!(to_wire(&vec![-0.0f64, 1.5]), serde_json::json!([0, 1.5]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_and_named_parameters_reach_the_same_argument() {
        let positional = Params::from_json(serde_json::json!([2])).expect("a list");
        let named = Params::from_json(serde_json::json!({"by": 2})).expect("an object");

        assert_eq!(positional.arg::<i32>("by", 0).expect("decodes"), 2);
        assert_eq!(named.arg::<i32>("by", 0).expect("decodes"), 2);
    }

    #[test]
    fn a_missing_argument_is_reported_not_panicked() {
        let params = Params::from_json(serde_json::json!([])).expect("a list");

        let error = params.arg::<i32>("by", 0).expect_err("missing");

        assert!(matches!(error, LivewireError::MalformedPayload(_)));
        assert!(error.to_string().contains("[by]"));
    }

    #[test]
    fn an_optional_argument_may_be_absent() {
        let params = Params::from_json(serde_json::json!([])).expect("a list");

        assert_eq!(params.optional::<i32>("by", 0).expect("absent is fine"), None);
    }

    #[test]
    fn a_wrongly_typed_argument_is_reported() {
        let params = Params::from_json(serde_json::json!(["two"])).expect("a list");

        let error = params.arg::<i32>("by", 0).expect_err("wrong type");

        assert!(error.to_string().contains("can't be decoded"));
    }

    #[test]
    fn mixed_parameters_are_rejected() {
        let error = Params::from_json(serde_json::json!("by=2")).expect_err("neither list nor object");

        assert!(matches!(error, LivewireError::MalformedPayload(_)));
    }

    #[test]
    fn the_refresh_signals_are_not_component_methods() {
        for method in ["$refresh", "$commit", "$set", "$sync", "__dispatch", "__lazyLoad"] {
            let call = Call {
                method: method.to_owned(),
                params: Params::default(),
                metadata: Map::new(),
            };
            assert!(call.is_signal(), "{method}");
        }

        let call = Call {
            method: "increment".to_owned(),
            params: Params::default(),
            metadata: Map::new(),
        };
        assert!(!call.is_signal());
    }

    #[test]
    fn effects_collect_into_lists() {
        let mut context = ComponentContext::mounting("id", "counter", None);

        context.push_effect("dispatches", Value::from("first"));
        context.push_effect("dispatches", Value::from("second"));
        context.add_effect("xjs", Value::from("console.log(1)"));

        assert_eq!(context.effects["dispatches"], serde_json::json!(["first", "second"]));
        assert_eq!(context.effects["xjs"], serde_json::json!("console.log(1)"));
    }
}
