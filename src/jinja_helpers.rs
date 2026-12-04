//! The framework's template helpers, added to the MiniJinja environment that renders
//! `.livewire` templates.
//!
//! [`register`] gives a component template the same filter, function, and global set as the
//! framework's own `.html` engine: `date`, `for_humans`, `escape`, `vite`, `route`, `attributes`,
//! the CSRF and session helpers, and the rest. The framework keeps its engine's helper module
//! private, so the helpers whose logic lives there are reproduced here; every helper that has a
//! public framework equivalent calls it instead.
//!
//! The session helpers read the session the engine put in the render context under
//! `laravel::session`, so a template uses the session that was current when it rendered.

use std::fmt;
use std::fmt::Write as _;
use std::sync::Arc;

use laravel::config::Config;
use laravel::session::Session;
use laravel::time::Dates;
use laravel::time::civil::{Date, DateTime};
use laravel::time::fmt::strtime;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ZonedDateTime};
use laravel::url::RouteParam;
use laravel::view::minijinja::value::{Kwargs, Object, ObjectRepr, Rest, ValueKind, from_args};
use laravel::view::minijinja::{AutoEscape, Environment, Error, ErrorKind, Output, State, Value};
use laravel::view::{AttributeValue, Attributes, Html};
use laravel_core::context::{Context, Internals};
use laravel_core::html::escape;

/// The context key of the session the template was rendered with, which no template variable can
/// name.
const SESSION: &str = "laravel::session";
/// The context key of old input attached directly to a view, which no template variable can name.
const OLD_INPUT: &str = "laravel::old_input";

/// Adds the framework's template helpers to a `.livewire` environment.
///
/// The filters are `date`, `for_humans`, `compact_for_humans`, `escape`, `e`, and `js`; the
/// functions are `vite`, `vite_react_refresh`, `csp_nonce`, `head`, `url`, `route`, `attributes`,
/// `vendor_asset`, `csrf_token`, `csrf_field`, `session`, `error`, and `old`; and the globals
/// `app_name`, `app_url`, `mail_logo`, and `mail_text` come from the application's configuration.
///
/// [`format`] becomes the environment's formatter: `None` prints nothing, booleans print
/// `true`/`false`, safe markup prints unescaped, and strings escape HTML without escaping slashes.
pub fn register(environment: &mut Environment<'static>) {
    let configuration = Context::current()
        .map_or_else(Config::default, |context| context.config().as_ref().clone());

    environment.add_global("app_name", configuration.app.name.clone());
    environment.add_global("app_url", configuration.app.url.clone());
    environment.add_global("mail_logo", Value::from(configuration.mail.logo));
    // Component templates are HTML, so they never render a mail's text version.
    environment.add_global("mail_text", false);

    environment.set_formatter(format);

    environment.add_filter("date", date);
    environment.add_filter("for_humans", |value: &Value| for_humans(value, false));
    environment.add_filter("compact_for_humans", |value: &Value| for_humans(value, true));
    environment.add_filter("escape", escape_filter);
    environment.add_filter("e", escape_filter);
    environment.add_filter("js", |value: Value| -> Result<Value, Error> {
        laravel::view::js(&value)
            .map(|script| Value::from_safe_string(script.into_string()))
            .map_err(|error| helper_error(&error))
    });

    environment.add_function(
        "vite",
        |entries: Rest<Value>| -> Result<Value, Error> {
            Ok(Value::from_safe_string(
                laravel::view::vite(strings(&entries)?).into_string(),
            ))
        },
    );
    environment.add_function("vite_react_refresh", || {
        Value::from_safe_string(laravel::view::vite_react_refresh().into_string())
    });
    environment.add_function("csp_nonce", || laravel::view::csp_nonce().unwrap_or_default());
    environment.add_function("head", |state: &State| {
        if state.lookup("inertia_head").is_some() {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                "`head()` can't be used in an Inertia root view, because `{{ inertia_head }}` already renders the head",
            ));
        }

        laravel::head::render()
            .map(|head| Value::from_safe_string(head.into_string()))
            .map_err(|error| helper_error(&error))
    });
    environment.add_function("url", |path: &str| laravel::url::to(path));
    environment.add_function("route", route);
    environment.add_function("attributes", attributes);
    environment.add_function("vendor_asset", |namespace: &str, path: &str| {
        laravel::url::vendor_asset(namespace, path)
    });
    environment.add_function("csrf_token", |state: &State| {
        needed_session(state, "csrf_token").map(|session| session.token())
    });
    environment.add_function("csrf_field", |state: &State| {
        needed_session(state, "csrf_field")
            .map(|session| Value::from_safe_string(token_field(&session.token())))
    });
    environment.add_function("session", |state: &State, name: &str| -> Result<Value, Error> {
        Ok(needed_session(state, "session")?
            .get::<serde_json::Value>(name)
            .map_or_else(|| Value::from(()), |value| json_value(&value)))
    });
    environment.add_function("error", error);
    environment.add_function("old", |state: &State, name: &str, default: Option<Value>| {
        let value = old_input(state, name)
            .or_else(|| session(state).and_then(|session| session.old::<serde_json::Value>(name)));
        value.map_or_else(
            || default.unwrap_or_else(|| Value::from(())),
            |value| json_value(&value),
        )
    });
}

/// The output formatter the framework uses: `None` prints nothing, booleans print
/// `true`/`false`, safe markup prints unescaped, and strings escape HTML without escaping
/// slashes.
///
/// # Errors
///
/// Fails when the value can't be written to the output, or when a value that isn't a string can't
/// be escaped.
pub fn format(output: &mut Output<'_>, state: &State<'_, '_>, value: &Value) -> Result<(), Error> {
    if value.is_none() {
        return Ok(());
    }
    if let Some(attributes) = value.downcast_object_ref::<TemplateAttributes>() {
        // Attribute values already carry their individual escaping policies, so the merged
        // markup must not be escaped again.
        return Ok(output.write_str(&attributes.markup())?);
    }
    if value.kind() == ValueKind::Bool {
        return Ok(output.write_str(if value.is_true() { "true" } else { "false" })?);
    }
    if state.auto_escape() != AutoEscape::Html || value.is_safe() {
        return laravel::view::minijinja::escape_formatter(output, state, value);
    }
    match value.as_str() {
        Some(text) => Ok(output.write_str(&escape(text))?),
        None => laravel::view::minijinja::escape_formatter(output, state, value),
    }
}

/// The `|escape` / `|e` filter: escapes a value once, and leaves safe markup and attributes alone.
///
/// # Errors
///
/// Fails when the value is undefined, since printing an undefined value is an error.
pub fn escape_filter(value: &Value) -> Result<Value, Error> {
    if value.is_safe() {
        return Ok(value.clone());
    }
    if let Some(attributes) = value.downcast_object_ref::<TemplateAttributes>() {
        return Ok(Value::from_safe_string(attributes.markup()));
    }
    if value.is_undefined() {
        return Err(Error::from(ErrorKind::UndefinedError));
    }
    let text = if value.is_none() {
        String::new()
    } else {
        value.to_string()
    };
    Ok(Value::from_safe_string(escape(&text)))
}

/// The context entry that makes a rendered template's session available to `session(..)`,
/// `csrf_token()`, and `csrf_field()`.
///
/// The engine must put this entry in the render context under its own key, so that a template that
/// renders during a request uses the session of that request and not a later one.
#[must_use]
pub fn session_context(session: Option<&Session>) -> Value {
    match session {
        Some(session) => Value::from_iter([(SESSION, Value::from_object(TemplateSession(session.clone())))]),
        None => Value::from_iter(Vec::<(String, Value)>::new()),
    }
}

/// The context entry that makes old input available to `old(..)`.
#[must_use]
pub fn old_input_context(input: Option<&serde_json::Map<String, serde_json::Value>>) -> Value {
    match input {
        Some(input) => Value::from_iter([(OLD_INPUT, Value::from_object(TemplateOldInput(input.clone())))]),
        None => Value::from_iter(Vec::<(String, Value)>::new()),
    }
}

#[derive(Debug)]
struct TemplateSession(Session);

impl Object for TemplateSession {}

#[derive(Debug)]
struct TemplateOldInput(serde_json::Map<String, serde_json::Value>);

impl Object for TemplateOldInput {}

/// The old input attached directly to the view.
fn old_input(state: &State<'_, '_>, name: &str) -> Option<serde_json::Value> {
    let lookup = state.lookup(OLD_INPUT)?;
    let input = lookup.downcast_object_ref::<TemplateOldInput>()?;
    get_input(&input.0, name).cloned()
}

/// The session that the template was rendered with, never the current request's session.
fn session(state: &State<'_, '_>) -> Option<Session> {
    state
        .lookup(SESSION)?
        .downcast_object_ref::<TemplateSession>()
        .map(|session| session.0.clone())
}

fn needed_session(state: &State<'_, '_>, helper: &str) -> Result<Session, Error> {
    session(state).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidOperation,
            format!("`{helper}()` needs a session: use it in routes of the `web` group, which start one"),
        )
    })
}

/// The value at a dot-notation path in a map of input, as the framework's `input::get` reads it.
fn get_input<'a>(
    input: &'a serde_json::Map<String, serde_json::Value>,
    path: &str,
) -> Option<&'a serde_json::Value> {
    let mut segments = path.split('.');
    let mut value = input.get(segments.next()?)?;

    for segment in segments {
        value = match value {
            serde_json::Value::Object(object) => object.get(segment)?,
            serde_json::Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }

    Some(value)
}

/// A helper's arguments as one list of strings. Each argument is a string or a list of strings.
fn strings(args: &[Value]) -> Result<Vec<String>, Error> {
    let mut strings = Vec::new();
    for arg in args {
        match arg.as_str() {
            Some(string) => strings.push(string.to_owned()),
            None => {
                for string in arg.try_iter()? {
                    strings.push(string.to_string());
                }
            }
        }
    }
    Ok(strings)
}

fn json_map(map: &serde_json::Map<String, serde_json::Value>) -> Value {
    map.iter()
        .map(|(name, value)| (name.clone(), json_value(value)))
        .collect()
}

/// Converts a JSON value into a template value.
///
/// `Value::from_serialize` can't do this, because `serde_json` serializes a number as a map when
/// its `arbitrary_precision` feature is on, as it is here.
fn json_value(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::from(()),
        serde_json::Value::Bool(value) => Value::from(*value),
        serde_json::Value::String(value) => Value::from(value.clone()),
        serde_json::Value::Array(values) => values.iter().map(json_value).collect(),
        serde_json::Value::Object(map) => json_map(map),
        serde_json::Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                Value::from(value)
            } else if let Some(value) = number.as_u64() {
                Value::from(value)
            } else if let Some(value) = number.as_f64().filter(|value| value.is_finite()) {
                Value::from(value)
            } else {
                Value::from(number.to_string())
            }
        }
    }
}

/// `{{ error("email") }}` returns the field's first message from `errors`, or nothing. Fields are
/// named with dots, as in `old(..)`. `error("email", form="login")` reads the `login` form's
/// errors instead.
#[expect(
    clippy::needless_pass_by_value,
    reason = "MiniJinja passes keyword arguments by value"
)]
fn error(state: &State<'_, '_>, field: &str, options: Kwargs) -> Result<Value, Error> {
    let form: Option<&str> = options.get("form")?;
    options.assert_all_used()?;

    let errors = match form {
        None => state.lookup("errors"),
        Some(form) => state
            .lookup("form_errors")
            .and_then(|forms| forms.get_item(&Value::from(form)).ok()),
    };
    Ok(errors
        .and_then(|errors| errors.get_item(&Value::from(field)).ok())
        .filter(|messages| messages.kind() == ValueKind::Seq)
        .and_then(|messages| messages.get_item(&Value::from(0)).ok())
        .filter(|message| !message.is_undefined())
        .unwrap_or_else(|| Value::from(())))
}

fn helper_error(error: &laravel::Error) -> Error {
    Error::new(ErrorKind::InvalidOperation, error.to_string())
}

/// A hidden `_token` input, reproduced from the framework's private `session::token_field` because
/// the helper must use the session the engine put in the render context.
fn token_field(token: &str) -> String {
    format!(
        r#"<input type="hidden" name="_token" value="{}" autocomplete="off">"#,
        escape(token)
    )
}

// ---------------------------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------------------------

const DEFAULT_FORMAT: &str = "%B %-d, %Y";

/// `{{ post.created_at|date }}`, `{{ post.created_at|date("%b %-d, %H:%M") }}`,
/// `{{ post.created_at|date(tz="America/Chicago") }}`: the date in strftime's format, in UTC
/// unless given another timezone.
#[expect(
    clippy::needless_pass_by_value,
    reason = "MiniJinja passes keyword arguments by value"
)]
fn date(value: &Value, format: Option<&str>, kwargs: Kwargs) -> Result<Value, Error> {
    let zone = zone(&kwargs)?;
    kwargs.assert_all_used()?;
    let Some(date) = read(value, "date", &zone)? else {
        return Ok(Value::from(()));
    };

    strtime::format(format.unwrap_or(DEFAULT_FORMAT), &date)
        .map(Value::from)
        .map_err(|error| {
            Error::new(
                ErrorKind::InvalidOperation,
                format!("`date` can't format the date: {error}"),
            )
        })
}

fn for_humans(value: &Value, compact: bool) -> Result<Value, Error> {
    if let Some(date) = value.as_str().and_then(date_only) {
        return Ok(Value::from(if compact {
            date.compact_for_humans()
        } else {
            date.for_humans()
        }));
    }

    let filter = if compact {
        "compact_for_humans"
    } else {
        "for_humans"
    };
    let Some(then) = read(value, filter, &TimeZone::UTC)? else {
        return Ok(Value::from(()));
    };

    Ok(Value::from(if compact {
        then.compact_for_humans()
    } else {
        then.for_humans()
    }))
}

fn date_only(text: &str) -> Option<Date> {
    // Jiff also reads a date from the start of a date-time, so only the date's own form counts.
    text.parse::<Date>()
        .ok()
        .filter(|date| date.to_string() == text)
}

fn read(value: &Value, filter: &str, zone: &TimeZone) -> Result<Option<ZonedDateTime>, Error> {
    if value.is_none() || value.is_undefined() {
        return Ok(None);
    }

    if value.kind() == ValueKind::Number {
        return i64::try_from(value.clone())
            .ok()
            .and_then(|seconds| Timestamp::from_second(seconds).ok())
            .map(|timestamp| Some(timestamp.to_zoned_datetime(zone.clone())))
            .ok_or_else(|| unreadable(filter, &value.to_string()));
    }

    let Some(text) = value.as_str() else {
        return Err(unreadable(filter, &value.to_string()));
    };
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return Ok(Some(timestamp.to_zoned_datetime(zone.clone())));
    }
    if let Ok(zoned) = text.parse::<ZonedDateTime>() {
        return Ok(Some(zoned.with_time_zone(zone.clone())));
    }
    if let Ok(datetime) = text.parse::<DateTime>() {
        return datetime
            .to_zoned_datetime(zone.clone())
            .map(Some)
            .map_err(|_| unreadable(filter, text));
    }
    if let Ok(date) = text.parse::<Date>() {
        return date
            .to_zoned_datetime(zone.clone())
            .map(Some)
            .map_err(|_| unreadable(filter, text));
    }

    Err(unreadable(filter, text))
}

fn unreadable(filter: &str, value: &str) -> Error {
    Error::new(
        ErrorKind::InvalidOperation,
        format!(
            "`{filter}` can't read `{value}` as a date: give it a timestamp such as `2026-10-05T14:30:00Z`, \
             a date such as `2026-10-05`, or a Unix timestamp"
        ),
    )
}

fn zone(kwargs: &Kwargs) -> Result<TimeZone, Error> {
    kwargs.get::<Option<&str>>("tz")?.map_or_else(
        || Ok(TimeZone::UTC),
        |name| {
            TimeZone::get(name).map_err(|_| {
                Error::new(
                    ErrorKind::InvalidOperation,
                    format!("`{name}` isn't a timezone, such as `UTC` or `America/Chicago`"),
                )
            })
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Attributes
// ---------------------------------------------------------------------------------------------

fn attributes(given: Option<Value>) -> Result<Value, Error> {
    match given {
        Some(given) if given.downcast_object_ref::<TemplateAttributes>().is_some() => Ok(given),
        Some(given) if !given.is_undefined() && !given.is_none() => {
            let mut attributes = Attributes::new();
            insert_map(&mut attributes, &given)?;
            Ok(Value::from_object(TemplateAttributes(attributes)))
        }
        _ => Ok(Value::from_object(TemplateAttributes(Attributes::new()))),
    }
}

#[derive(Debug)]
struct TemplateAttributes(Attributes);

impl TemplateAttributes {
    fn markup(&self) -> String {
        self.0.to_string()
    }
}

impl Object for TemplateAttributes {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }

    fn is_true(self: &Arc<Self>) -> bool {
        !self.0.is_empty()
    }

    fn render(self: &Arc<Self>, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }

    fn call_method(
        self: &Arc<Self>,
        _: &State<'_, '_>,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Error> {
        let attributes = match method {
            "merge" => {
                let (map, kwargs): (Option<Value>, Kwargs) = from_args(args)?;
                let mut defaults = Attributes::new();
                if let Some(map) = map {
                    insert_map(&mut defaults, &map)?;
                }
                for name in kwargs.args() {
                    insert(&mut defaults, name, &kwargs.get::<Value>(name)?)?;
                }
                self.0.merge(defaults)
            }
            "only" | "except" => {
                let names = strings(args)?;
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                if method == "only" {
                    self.0.only(&names)
                } else {
                    self.0.except(&names)
                }
            }
            "has" => {
                let (name,): (&str,) = from_args(args)?;
                return Ok(Value::from(self.0.has(name)));
            }
            "get" => {
                let (name,): (&str,) = from_args(args)?;
                return Ok(match self.0.get(name) {
                    Some(AttributeValue::Text(text)) => Value::from(text.as_str()),
                    Some(AttributeValue::Html(html)) => {
                        Value::from_safe_string(html.as_str().to_owned())
                    }
                    Some(AttributeValue::Flag(flag)) => Value::from(*flag),
                    None => Value::from(()),
                });
            }
            _ => return Err(Error::from(ErrorKind::UnknownMethod)),
        };
        Ok(Value::from_object(Self(attributes)))
    }
}

fn insert_map(attributes: &mut Attributes, map: &Value) -> Result<(), Error> {
    if map.kind() != ValueKind::Map {
        return Err(Error::new(
            ErrorKind::InvalidOperation,
            format!("attributes are a map of names and values, not {}", map.kind()),
        ));
    }
    for name in map.try_iter()? {
        let value = map.get_item(&name)?;
        insert(attributes, &name.to_string(), &value)?;
    }
    Ok(())
}

fn insert(attributes: &mut Attributes, name: &str, value: &Value) -> Result<(), Error> {
    let value = match value.kind() {
        ValueKind::Undefined | ValueKind::None => AttributeValue::Flag(false),
        ValueKind::Bool => AttributeValue::Flag(value.is_true()),
        ValueKind::String if value.is_safe() => AttributeValue::Html(Html::raw(value.to_string())),
        ValueKind::Seq | ValueKind::Map if name == "class" => {
            AttributeValue::Text(classes(value)?.join(" "))
        }
        ValueKind::String | ValueKind::Number => AttributeValue::Text(value.to_string()),
        _ => {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!(
                    "the attribute `{name}` is a {}: only `class` may be a list or map",
                    value.kind()
                ),
            ));
        }
    };
    attributes
        .insert(name, value)
        .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))
}

fn classes(value: &Value) -> Result<Vec<String>, Error> {
    let mut classes = Vec::new();
    match value.kind() {
        ValueKind::Map => {
            for class in value.try_iter()? {
                if value.get_item(&class)?.is_true() {
                    classes.push(class.to_string());
                }
            }
        }
        ValueKind::Seq => {
            for item in value.try_iter()? {
                classes.extend(classes_of(&item)?);
            }
        }
        _ => classes.extend(classes_of(value)?),
    }
    Ok(classes)
}

fn classes_of(item: &Value) -> Result<Vec<String>, Error> {
    match item.kind() {
        ValueKind::Map => classes(item),
        ValueKind::Undefined | ValueKind::None => Ok(Vec::new()),
        ValueKind::Bool if !item.is_true() => Ok(Vec::new()),
        ValueKind::String | ValueKind::Number => Ok(vec![item.to_string()]),
        kind => Err(Error::new(
            ErrorKind::InvalidOperation,
            format!("a class is a string, or a map of classes to conditions, not a {kind}"),
        )),
    }
}

// ---------------------------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------------------------
//
// The framework generates a URL from a handler name with `RouteTable::destination_named`, which is
// private. These functions reproduce it on top of the public `RouteTable::iter`, and reproduce the
// private pattern, domain, and query helpers it relies on.

/// The URL of the route whose handler's path ends with `name`, as in `route("posts::show", post)`.
/// Positional arguments fill the route's parameters in order. Keyword arguments fill parameters by
/// name, or else the query string.
#[expect(
    clippy::needless_pass_by_value,
    reason = "MiniJinja passes functions their arguments by value"
)]
fn route(name: &str, parameters: Rest<Value>, named: Kwargs) -> Result<String, Error> {
    let mut params = Params {
        positional: parameters
            .iter()
            .map(param)
            .collect::<Result<_, _>>()?,
        named: Vec::new(),
    };
    for key in named.args() {
        params
            .named
            .push((key.to_owned(), param(&named.get::<Value>(key)?)?));
    }

    let context = Context::expect("route()");
    destination_named(
        context.part::<laravel::routing::RouteTable>(),
        name,
        params,
        context.origin(),
    )
    .map_err(|problem| Error::new(ErrorKind::InvalidOperation, problem))
}

fn param(value: &Value) -> Result<Box<dyn RouteParam>, Error> {
    match value.kind() {
        ValueKind::String | ValueKind::Number | ValueKind::Map => {
            Ok(Box::new(TemplateParam(value.clone())))
        }
        kind => Err(Error::new(
            ErrorKind::InvalidOperation,
            format!(
                "a route parameter must be a string, a number or a map with an `id`, not {kind}"
            ),
        )),
    }
}

/// A route parameter from a template: a string, a number, or a map such as a post. A map fills a
/// placeholder with its `id`, or with the field that the placeholder names, as `{post:slug}` does.
struct TemplateParam(Value);

impl RouteParam for TemplateParam {
    fn to_route_param(&self) -> String {
        self.__to_route_field(None).unwrap_or_default()
    }

    fn __to_route_field(&self, field: Option<&str>) -> Result<String, String> {
        if self.0.kind() != ValueKind::Map {
            return Ok(self.0.to_string());
        }
        match self.0.get_attr(field.unwrap_or("id")) {
            Ok(value) if matches!(value.kind(), ValueKind::String | ValueKind::Number) => {
                Ok(value.to_string())
            }
            _ => Err(match field {
                None => {
                    "a route parameter given a map uses its `id`, which this one doesn't have: \
                     pass the value itself, such as `post.slug`"
                        .to_owned()
                }
                Some(field) => format!(
                    "the map has no `{field}` for `{{..:{field}}}` to fill the placeholder with"
                ),
            }),
        }
    }
}

/// Route parameters by position and by name, as `RouteTable::destination` consumes them.
struct Params {
    positional: Vec<Box<dyn RouteParam>>,
    named: Vec<(String, Box<dyn RouteParam>)>,
}

impl Params {
    fn take(&mut self, name: &str) -> Option<Box<dyn RouteParam>> {
        match self.named.iter().position(|(key, _)| key == name) {
            Some(index) => Some(self.named.remove(index).1),
            None if !self.positional.is_empty() => Some(self.positional.remove(0)),
            None => None,
        }
    }
}

/// A route handler's name is its type path, which has no space; the other route targets describe
/// themselves with spaces, such as `view about`.
fn is_handler(name: &str) -> bool {
    !name.contains(' ')
}

fn destination_named(
    table: &laravel::routing::RouteTable,
    name: &str,
    params: Params,
    origin: &str,
) -> Result<String, String> {
    let ends_with = |handler: &str, name: &str| {
        handler == name
            || handler
                .strip_suffix(name)
                .is_some_and(|parent| parent.ends_with("::"))
    };

    let mut handlers: Vec<&str> = table
        .iter()
        .map(|info| info.handler.as_str())
        .filter(|handler| is_handler(handler))
        .collect();
    handlers.sort_unstable();
    handlers.dedup();

    let matches: Vec<&str> = handlers
        .iter()
        .copied()
        .filter(|handler| ends_with(handler, name))
        .collect();
    match matches.as_slice() {
        [handler] => destination(table, handler, params, origin),
        [] => {
            let last = name.rsplit("::").next().unwrap_or(name);
            let similar: Vec<String> = handlers
                .iter()
                .filter(|handler| ends_with(handler, last))
                .map(|handler| format!("`{handler}`"))
                .collect();
            let hint = if similar.is_empty() {
                "`route:list` lists them".to_owned()
            } else {
                format!("did you mean {}?", similar.join(", "))
            };

            Err(format!("no route's handler is `{name}`: {hint}"))
        }
        _ => Err(format!(
            "`{name}` could be the handler of more than one route: name more of its path, such as {}",
            matches
                .iter()
                .map(|handler| format!("`{handler}`"))
                .collect::<Vec<_>>()
                .join(" or ")
        )),
    }
}

fn destination(
    table: &laravel::routing::RouteTable,
    handler: &str,
    mut params: Params,
    origin: &str,
) -> Result<String, String> {
    let (uri, domain) = only_route(table, handler)?;
    let route = format!("{}{uri}", domain.unwrap_or_default());
    let unfilled = |unfilled: Unfilled<'_>| -> String {
        match unfilled {
            Unfilled::Missing(param) => {
                format!("missing parameter `{param}` for `{handler}` ({route})")
            }
            Unfilled::AfterOmitted { param, omitted } => format!(
                "parameter `{param}` for `{handler}` ({route}) can't be filled while `{omitted}` before it is left out"
            ),
            Unfilled::Invalid { param, problem } => {
                format!("parameter `{param}` for `{handler}` ({route}) can't be filled: {problem}")
            }
        }
    };

    let origin = match domain {
        Some(pattern) => {
            let domain = Domain::parse(pattern)?;
            origin_on(&domain.host(&mut params).map_err(&unfilled)?, origin)
        }
        None => origin.to_owned(),
    };
    let path = fill(uri, &mut params).map_err(&unfilled)?;

    if let Some(unused) = params.positional.first() {
        return Err(format!(
            "unused parameter `{}` for `{handler}` ({route})",
            unused.to_route_param()
        ));
    }

    Ok(destination_url(&origin, &path))
}

/// The URI and domain of the routes the handler handles. A URL can name them only when every route
/// has the same ones.
fn only_route<'a>(
    table: &'a laravel::routing::RouteTable,
    handler: &str,
) -> Result<(&'a str, Option<&'a str>), String> {
    let mut routes: Vec<(&str, Option<&str>)> = table
        .iter()
        .filter(|info| info.handler == handler)
        .map(|info| (info.uri.as_str(), info.domain.as_deref()))
        .collect();
    routes.sort_unstable();
    routes.dedup();

    match routes.as_slice() {
        [route] => Ok(*route),
        [] => Err(format!("`{handler}` doesn't handle any route")),
        _ => {
            let routes = routes
                .iter()
                .map(|(uri, domain)| format!("{}{uri}", domain.unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(", ");

            Err(format!(
                "`{handler}` handles more than one route ({routes}): give each its own handler, \
                 or make the others redirects with `route.redirect(..)`"
            ))
        }
    }
}

fn destination_url(origin: &str, path: &str) -> String {
    let stripped = path
        .strip_prefix('/')
        .filter(|rest| rest.is_empty() || rest.starts_with('?'));
    format!("{origin}{}", stripped.unwrap_or(path))
}

/// Why a route's domain or URI parameters couldn't be filled.
enum Unfilled<'a> {
    /// A required parameter has no value.
    Missing(&'a str),
    /// An optional parameter has a value, but an optional parameter before it doesn't, so the URL
    /// would read the value as the earlier parameter's.
    AfterOmitted {
        param: &'a str,
        omitted: &'a str,
    },
    /// The value can't fill the parameter, such as a domain label with a dot, or a map without
    /// the field the parameter names, as `{post:slug}` does.
    Invalid {
        param: &'a str,
        problem: String,
    },
}

/// Fill a URI's parameters by name, then in order. Named parameters that aren't in the URI become
/// the query string. Unused positional parameters stay in `params`.
fn fill<'a>(uri: &'a str, params: &mut Params) -> Result<String, Unfilled<'a>> {
    let mut path = String::new();
    let mut omitted = None;

    for segment in uri.split('/').filter(|segment| !segment.is_empty()) {
        let Segment { text, placeholder } = Segment::parse(segment);
        let Some(Placeholder {
            name,
            field,
            wildcard,
            optional,
        }) = placeholder
        else {
            path.push('/');
            path.push_str(&encode_text(&text));
            continue;
        };
        let value = params
            .take(name)
            .map(|value| value.__to_route_field(field))
            .transpose()
            .map_err(|problem| Unfilled::Invalid { param: name, problem })?
            .filter(|value| !value.is_empty());
        if optional && value.is_none() {
            omitted.get_or_insert(name);
            continue;
        }
        let value = value.ok_or(Unfilled::Missing(name))?;
        if let Some(omitted) = omitted {
            return Err(Unfilled::AfterOmitted {
                param: name,
                omitted,
            });
        }
        path.push('/');
        path.push_str(&encode_text(&text));
        path.push_str(&if wildcard {
            encode_path(&value)
        } else {
            encode_segment(&value)
        });
    }

    if path.is_empty() {
        path.push('/');
    }

    let query: Vec<_> = std::mem::take(&mut params.named)
        .into_iter()
        .map(|(name, value)| (name, value.to_route_param()))
        .collect();
    if !query.is_empty() {
        path.push('?');
        path.push_str(&form_urlencode(&query));
    }

    Ok(path)
}

/// Percent-encode a query string as `application/x-www-form-urlencoded` does: spaces become `+`,
/// and every byte except an ASCII letter, digit, `*`, `-`, `.`, or `_` becomes `%XX`.
fn form_urlencode(pairs: &[(String, String)]) -> String {
    let mut encoded = String::new();
    for (index, (name, value)) in pairs.iter().enumerate() {
        if index > 0 {
            encoded.push('&');
        }
        form_encode_into(name, &mut encoded);
        encoded.push('=');
        form_encode_into(value, &mut encoded);
    }
    encoded
}

fn form_encode_into(text: &str, encoded: &mut String) {
    for byte in text.bytes() {
        match byte {
            b' ' => encoded.push('+'),
            b'*' | b'-' | b'.' | b'_' => encoded.push(byte as char),
            byte if byte.is_ascii_alphanumeric() => encoded.push(byte as char),
            byte => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
}

/// Percent-encode each segment of a wildcard parameter's value, keeping its slashes.
fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_segment(segment: &str) -> String {
    // Clients resolve `.` and `..` segments away, so they'd leave the route.
    match segment {
        "." => return "%2E".to_owned(),
        ".." => return "%2E%2E".to_owned(),
        _ => {}
    }

    let mut encoded = String::with_capacity(segment.len());

    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }

    encoded
}

/// A segment of a route's URI: static text, optionally followed by a placeholder, as in
/// `post-{id}`.
struct Segment<'a> {
    text: String,
    placeholder: Option<Placeholder<'a>>,
}

impl<'a> Segment<'a> {
    fn parse(segment: &'a str) -> Self {
        let mut text = String::new();
        let mut characters = segment.char_indices().peekable();

        while let Some((index, character)) = characters.next() {
            match character {
                '{' | '}' if characters.next_if(|(_, next)| *next == character).is_some() => {
                    text.push(character);
                }
                '{' => {
                    let placeholder = segment[index + 1..].strip_suffix('}').map(Placeholder::parse);
                    return Self { text, placeholder };
                }
                _ => text.push(character),
            }
        }

        Self {
            text,
            placeholder: None,
        }
    }
}

/// A placeholder between braces: `{name}`, the wildcard `{*name}` that spans segments, or the
/// optional `{name?}`. `{post:slug}` names the field that route model binding uses to find the
/// post.
struct Placeholder<'a> {
    name: &'a str,
    field: Option<&'a str>,
    wildcard: bool,
    optional: bool,
}

impl<'a> Placeholder<'a> {
    fn parse(placeholder: &'a str) -> Self {
        let (name, optional) = placeholder
            .strip_suffix('?')
            .map_or((placeholder, false), |name| (name, true));
        let (name, wildcard) = name
            .strip_prefix('*')
            .map_or((name, false), |name| (name, true));
        let (name, field) = name
            .split_once(':')
            .map_or((name, None), |(name, field)| (name, Some(field)));

        Self {
            name,
            field,
            wildcard,
            optional,
        }
    }
}

/// Percent-encode a route's static text as browsers do in a path, with uppercase hex digits. Other
/// characters, including `%`, stay as written.
fn encode_text(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());

    for byte in text.bytes() {
        if byte <= b' '
            || byte >= 0x7F
            || matches!(
                byte,
                b'"' | b'#' | b'<' | b'>' | b'?' | b'^' | b'`' | b'{' | b'}'
            )
        {
            let _ = write!(encoded, "%{byte:02X}");
        } else {
            encoded.push(byte as char);
        }
    }

    encoded
}

/// A host pattern's labels: literal text, or a `{parameter}`.
struct Domain {
    labels: Vec<Label>,
}

enum Label {
    Literal(String),
    Parameter(String),
}

impl Domain {
    fn parse(pattern: &str) -> Result<Self, String> {
        let mut labels = Vec::new();
        let mut names = Vec::new();
        for label in pattern.split('.') {
            if let Some(name) = label.strip_prefix('{').and_then(|name| name.strip_suffix('}')) {
                if name.is_empty()
                    || !name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                {
                    return Err(format!("invalid domain parameter `{name}`"));
                }
                if names.contains(&name) {
                    return Err(format!("duplicate domain parameter `{name}`"));
                }
                names.push(name);
                labels.push(Label::Parameter(name.to_owned()));
            } else if is_label(label) {
                labels.push(Label::Literal(label.to_ascii_lowercase()));
            } else {
                return Err(
                    "domains must contain host labels or `{parameters}`, without a scheme or port"
                        .to_owned(),
                );
            }
        }
        Ok(Self { labels })
    }

    /// The host with the parameters filled in.
    fn host<'p>(&'p self, params: &'p mut Params) -> Result<String, Unfilled<'p>> {
        let mut labels = Vec::new();
        for label in &self.labels {
            let value = match label {
                Label::Literal(value) => value.clone(),
                Label::Parameter(name) => {
                    let value = params
                        .take(name)
                        .ok_or(Unfilled::Missing(name))?
                        .to_route_param();
                    if !is_label(&value) {
                        return Err(Unfilled::Invalid {
                            param: name,
                            problem: format!("`{value}` isn't a single host label"),
                        });
                    }
                    value.to_ascii_lowercase()
                }
            };
            labels.push(value);
        }
        Ok(labels.join("."))
    }
}

/// The origin of a URL on `host`, with the scheme and port of `origin`.
fn origin_on(host: &str, origin: &str) -> String {
    let (scheme, rest) = match origin.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => ("http", origin),
    };
    let authority = rest.split('/').next().unwrap_or(rest);
    let port = authority
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .map_or_else(String::new, |port| format!(":{port}"));

    format!("{scheme}://{host}{port}")
}

fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
}

#[cfg(test)]
mod tests {
    use laravel::view::minijinja::{Environment, Value, context};
    use laravel_core::html::escape;

    use super::{AutoEscape, register};

    fn environment() -> Environment<'static> {
        let mut environment = Environment::new();
        register(&mut environment);
        environment.set_auto_escape_callback(|_| AutoEscape::Html);
        environment
    }

    #[tokio::test]
    async fn globals_come_from_the_application_configuration() {
        let application = laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_env("APP_NAME", "Livewire")
            .with_env("APP_URL", "https://livewire.test")
            .create();

        application
            .scope(async || {
                let environment = environment();
                assert_eq!(
                    environment.render_str("{{ app_name }}", ()).unwrap(),
                    "Livewire"
                );
                assert_eq!(
                    environment.render_str("{{ app_url }}", ()).unwrap(),
                    "https://livewire.test"
                );
            })
            .await;
    }

    #[test]
    fn strings_escape_html_without_escaping_slashes() {
        let text = r#"a<b>c&d'e"f/g"#;
        assert_eq!(
            environment()
                .render_str("{{ text }}", context! { text => text })
                .unwrap(),
            escape(text)
        );
        assert_eq!(escape(text), "a&lt;b&gt;c&amp;d&#039;e&quot;f/g");
    }

    #[test]
    fn none_prints_nothing_and_booleans_print_true_and_false() {
        let environment = environment();
        assert_eq!(environment.render_str("{{ none }}", ()).unwrap(), "");
        assert_eq!(environment.render_str("{{ true }}", ()).unwrap(), "true");
        assert_eq!(environment.render_str("{{ false }}", ()).unwrap(), "false");
    }

    #[test]
    fn safe_markup_prints_unescaped() {
        let environment = environment();
        let markup = Value::from_safe_string("<b>ok</b>".to_owned());
        assert_eq!(
            environment
                .render_str("{{ markup }}", context! { markup => markup })
                .unwrap(),
            "<b>ok</b>"
        );
    }

    #[test]
    fn escape_filter_escapes_once_and_leaves_safe_values_alone() {
        let environment = environment();
        assert_eq!(
            environment.render_str("{{ '<b>'|e }}", ()).unwrap(),
            "&lt;b&gt;"
        );
        assert_eq!(
            environment.render_str("{{ '<b>'|escape }}", ()).unwrap(),
            "&lt;b&gt;"
        );
        let markup = Value::from_safe_string("<b>ok</b>".to_owned());
        assert_eq!(
            environment
                .render_str("{{ markup|e }}", context! { markup => markup })
                .unwrap(),
            "<b>ok</b>"
        );
    }

    #[test]
    fn dates_read_timestamps_dates_and_unix_seconds() {
        let environment = environment();
        for source in [
            r#"{{ "2026-10-05T14:30:00Z"|date }}"#,
            r#"{{ "2026-10-05"|date }}"#,
        ] {
            assert_eq!(
                environment.render_str(source, ()).unwrap(),
                "October 5, 2026"
            );
        }
        assert_eq!(
            environment
                .render_str(r#"{{ 0|date("%Y-%m-%d %H:%M") }}"#, ())
                .unwrap(),
            "1970-01-01 00:00"
        );
        assert_eq!(environment.render_str("{{ missing|date }}", ()).unwrap(), "");
    }

    #[tokio::test]
    async fn for_humans_reads_the_same_values() {
        // A relative description needs the current time, which only the application provides.
        let application = laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .create();

        application
            .scope(async || {
                let environment = environment();
                for source in [
                    r#"{{ "2026-10-05T14:30:00Z"|for_humans }}"#,
                    r#"{{ "2026-10-05"|for_humans }}"#,
                    "{{ 0|for_humans }}",
                    "{{ 0|compact_for_humans }}",
                ] {
                    assert!(!environment.render_str(source, ()).unwrap().is_empty());
                }
                assert_eq!(
                    environment.render_str("{{ missing|for_humans }}", ()).unwrap(),
                    ""
                );
            })
            .await;
    }

    async fn show_post(laravel::routing::Params(post): laravel::routing::Params<String>) -> String {
        post
    }

    #[tokio::test]
    async fn route_builds_urls_from_handler_names_and_parameters() {
        let application = laravel::Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .with_env("APP_URL", "https://livewire.test")
            .with_routing(|routing, _| {
                routing.routes(|route| {
                    route.get("/posts/{post}", show_post);
                });
            })
            .create();

        application
            .scope(async || {
                let environment = environment();
                assert_eq!(
                    environment.render_str(r#"{{ route("show_post", 42) }}"#, ()).unwrap(),
                    "https://livewire.test/posts/42"
                );
                assert_eq!(
                    environment
                        .render_str(r#"{{ route("show_post", post=42, tab="comments") }}"#, ())
                        .unwrap(),
                    "https://livewire.test/posts/42?tab=comments"
                );
            })
            .await;
    }

    #[test]
    fn attributes_print_merged_markup_unescaped() {
        let environment = environment();
        assert_eq!(
            environment
                .render_str(
                    r#"{{ attributes({"title": "a&b", "hidden": false}) }}"#,
                    (),
                )
                .unwrap(),
            r#"title="a&amp;b""#
        );
        assert_eq!(
            environment
                .render_str(
                    r#"{{ attributes({"class": "mr-2"}).merge(class="btn") }}"#,
                    (),
                )
                .unwrap(),
            r#"class="btn mr-2""#
        );
    }
}
