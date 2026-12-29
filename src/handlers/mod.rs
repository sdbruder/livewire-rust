//! The endpoints the browser calls: the update handler, and the built runtime it loads.

use std::sync::Arc;

use futures_util::StreamExt;
use laravel::container::Inject;
use laravel::http::{Request, Response, StatusCode};
use serde_json::{Map, Value};

use crate::checksum;
use crate::component::{Call, Params};
use crate::context::{LivewireRequest, StreamItem};
use crate::error::LivewireError;
use crate::registry::ComponentRegistry;
use crate::snapshot::Snapshot;

/// Whether a request came from the browser runtime: it carries `X-Livewire` and a JSON body.
///
/// A request without both answers `404`, so a scanner cannot confirm the endpoint exists.
fn is_livewire_request(request: &Request) -> bool {
    request.header("x-livewire").is_some() && request.header("content-type").is_some_and(is_json_content_type)
}

/// Whether a `Content-Type` header names JSON: `application/json` or an `application/*+json`
/// type, with parameters allowed.
///
/// The check reads the media type, not the whole header: upstream's `isJson()` matched `/json`
/// anywhere, so a multipart boundary containing it passed.
fn is_json_content_type(header: &str) -> bool {
    let media_type = header.split(';').next().unwrap_or_default().trim();
    let Some((kind, subtype)) = media_type.split_once('/') else {
        return false;
    };
    let bytes = subtype.as_bytes();

    kind.eq_ignore_ascii_case("application")
        && (subtype.eq_ignore_ascii_case("json")
            || (bytes.len() > 5 && bytes[bytes.len() - 5..].eq_ignore_ascii_case(b"+json")))
}

/// Handles the browser's update request for a batch of components.
pub async fn update(registry: Inject<Arc<ComponentRegistry>>, request: Request) -> Response {
    let registry = Arc::clone(&registry);
    let config = registry.config().clone();

    if !is_livewire_request(&request) {
        return empty(StatusCode::NOT_FOUND);
    }

    // The body is read before it is parsed, so a chunked request without a content length still
    // hits the size guard.
    let limit = config.payload.max_size.unwrap_or(usize::MAX);
    let body = match read_body(request, limit).await {
        Ok(ReadBody::Bytes(pair)) => *pair,
        Ok(ReadBody::TooLarge { size }) => {
            return LivewireError::PayloadTooLarge { size, max: limit }.into_response(false);
        }
        Ok(ReadBody::Unreadable(error)) => return empty(error),
        Err(response) => return response,
    };

    let (bytes, request) = body;

    if bytes.is_empty() {
        return empty(StatusCode::NOT_FOUND);
    }

    let payload: Value = match serde_json::from_slice(&bytes) {
        Ok(payload) => payload,
        Err(_) => {
            return empty(StatusCode::NOT_FOUND);
        }
    };

    let Some(components) = payload.get("components").and_then(Value::as_array) else {
        return empty(StatusCode::NOT_FOUND);
    };
    if components.is_empty() {
        return empty(StatusCode::NOT_FOUND);
    }

    // Every component's envelope is checked before any count limit is applied, so a malformed
    // request is a `404` rather than a limit violation.
    let mut parsed = Vec::with_capacity(components.len());
    for component in components {
        let snapshot = component.get("snapshot").and_then(Value::as_str);
        let updates = component.get("updates").and_then(Value::as_object);
        let calls = component.get("calls").and_then(Value::as_array);

        let (Some(snapshot), Some(updates), Some(calls)) = (snapshot, updates, calls) else {
            return empty(StatusCode::NOT_FOUND);
        };

        let mut decoded = Vec::with_capacity(calls.len());
        for call in calls {
            let method = call.get("method").and_then(Value::as_str);
            let params = call.get("params").cloned().unwrap_or(Value::Array(Vec::new()));
            let metadata = call
                .get("metadata")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();

            let Some(method) = method else {
                return empty(StatusCode::NOT_FOUND);
            };

            match Params::from_json(params) {
                Ok(params) => decoded.push(Call {
                    method: method.to_owned(),
                    params,
                    metadata,
                }),
                Err(_) => return empty(StatusCode::NOT_FOUND),
            }
        }

        parsed.push((snapshot.to_owned(), updates.clone(), decoded));
    }

    if let Some(max) = config.payload.max_components
        && parsed.len() > max
    {
        return LivewireError::TooManyComponents {
            count: parsed.len(),
            max,
        }
        .into_response(false);
    }

    if let Some(max) = config.payload.max_calls {
        let count: usize = parsed.iter().map(|(_, _, calls)| calls.len()).sum();
        if count > max {
            return LivewireError::TooManyCalls { count, max }.into_response(false);
        }
    }

    // One request holds the whole batch's Livewire state, so the components share their render
    // stack and their response-level assets.
    // Rendering and the template helpers read the request-local state; the handler must use the
    // same instance, or the assets and checksums it reports come from a different request.
    let state = LivewireRequest::current().unwrap_or_default();
    state.set_update_route();
    state.set_http_request(Arc::new(request));

    // The batch runs in its own task so the response can start on the first frame. The task
    // shares this request's context, so `LivewireRequest::current()` and the action's services
    // still reach the same state.
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    state.set_stream_sink(sender.clone());

    let task_registry = Arc::clone(&registry);
    let task_state = Arc::clone(&state);
    laravel::task::spawn(async move {
        let _guard = SinkGuard(Arc::clone(&task_state));
        let item = match batch(task_registry, Arc::clone(&task_state), parsed).await {
            Ok(payload) => StreamItem::Payload(payload),
            Err(BatchError::Livewire(error)) => StreamItem::Error(error),
            Err(BatchError::Refused(response)) => StreamItem::Refused(response),
        };
        let _ = sender.send(item);
    });

    // The first item decides the response: a frame starts the event stream, anything else is the
    // whole answer. A refusal or an error that arrives before the first frame keeps its status.
    let Some(first) = receiver.recv().await else {
        return empty(StatusCode::INTERNAL_SERVER_ERROR);
    };

    match first {
        StreamItem::Frame(frame) => streaming_response(frame, receiver),
        StreamItem::Payload(payload) => {
            let mut response = Response::new(payload);
            if let Ok(value) = "application/json".parse() {
                response.headers_mut().insert("content-type", value);
            }
            response
        }
        StreamItem::Error(error) => error.into_response(config_is_debug(&registry)),
        StreamItem::Refused(response) => response,
    }
}

/// The event-stream response: the first frame, then every later item, ending after the payload.
fn streaming_response(first: Value, receiver: tokio::sync::mpsc::UnboundedReceiver<StreamItem>) -> Response {
    let items = futures_util::stream::once(async move { StreamItem::Frame(first) })
        .chain(futures_util::stream::unfold(receiver, |mut receiver| async move {
            receiver.recv().await.map(|item| (item, receiver))
        }))
        .filter_map(|item| async move {
            let bytes = match item {
                StreamItem::Frame(value) => serde_json::to_vec(&value).ok()?,
                StreamItem::Payload(bytes) => bytes,
                StreamItem::Error(_) | StreamItem::Refused(_) => return None,
            };

            Some(Ok::<_, std::convert::Infallible>(bytes::Bytes::from(bytes)))
        });

    let mut response = Response::new(laravel::axum::body::Body::from_stream(items));
    for (name, value) in [
        // The browser reads the frames as they arrive; nothing may buffer or cache them.
        ("content-type", "text/event-stream"),
        ("cache-control", "no-cache"),
        ("x-livewire-stream", "true"),
        ("x-accel-buffering", "no"),
    ] {
        if let Ok(value) = value.parse() {
            response.headers_mut().insert(name, value);
        }
    }

    response
}

/// Clears the request's stream sink when the update task ends, so the response body's receiver
/// sees the channel close even if the task panicked.
struct SinkGuard(Arc<LivewireRequest>);

impl Drop for SinkGuard {
    fn drop(&mut self) {
        self.0.clear_stream_sink();
    }
}

/// Why the batch did not produce a response body.
enum BatchError {
    /// The update failed; the handler answers with its status.
    Livewire(LivewireError),
    /// A guard refused the update, and its response is the answer.
    Refused(Response),
}

/// Runs the batch's checks and updates, and returns the final response body.
async fn batch(
    registry: Arc<ComponentRegistry>,
    state: Arc<LivewireRequest>,
    parsed: Vec<(String, Map<String, Value>, Vec<Call>)>,
) -> Result<Vec<u8>, BatchError> {
    let prepared = preflight(&registry, &state, parsed).await?;

    let mut responses = Vec::with_capacity(prepared.len());
    for (snapshot, updates, calls) in prepared {
        if crate::render::should_skip(&registry, &snapshot, &updates, &calls) {
            let id = snapshot.id().map_err(BatchError::Livewire)?.to_owned();
            responses.push(serde_json::json!({"skip": true, "id": id}));
            continue;
        }

        let http = state.http_request();
        let updated = crate::render::update(&registry, &snapshot, updates, calls, http)
            .await
            .map_err(BatchError::Livewire)?;

        let mut entry = Map::new();
        if let Some(snapshot) = &updated.snapshot {
            entry.insert("snapshot".to_owned(), Value::from(snapshot.encode()));
        }
        entry.insert("effects".to_owned(), Value::Object(updated.effects));
        responses.push(Value::Object(entry));
    }

    let assets: Map<String, Value> = state
        .take_assets()
        .into_iter()
        .map(|(key, html)| (key, Value::from(html)))
        .collect();

    let body = serde_json::json!({
        "components": responses,
        "assets": Value::Object(assets),
    });

    serde_json::to_vec(&body).map_err(|error| {
        BatchError::Livewire(LivewireError::MalformedPayload(format!(
            "the response could not be encoded: {error}"
        )))
    })
}

/// Checks every component's checksum and guards before any action runs, so a refusal or a
/// malformed snapshot keeps its own status instead of truncating a stream.
async fn preflight(
    registry: &Arc<ComponentRegistry>,
    state: &Arc<LivewireRequest>,
    parsed: Vec<(String, Map<String, Value>, Vec<Call>)>,
) -> Result<Vec<(Snapshot, Map<String, Value>, Vec<Call>)>, BatchError> {
    let mut prepared = Vec::with_capacity(parsed.len());

    for (json, updates, calls) in parsed {
        let snapshot = Snapshot::parse(&json).map_err(BatchError::Livewire)?;
        verify_checksum(registry, state, &snapshot)
            .await
            .map_err(BatchError::Livewire)?;

        if let Some(page) = page_of(&snapshot)
            && let Some(http) = state.http_request()
        {
            for guard in registry.persistent_guards() {
                if let Some(response) = guard.handle(&http, &page).await {
                    return Err(BatchError::Refused(response));
                }
            }
        }

        prepared.push((snapshot, updates, calls));
    }

    Ok(prepared)
}

/// Whether the application renders detailed errors, which its debug mode decides.
fn config_is_debug(registry: &ComponentRegistry) -> bool {
    let _ = registry;

    laravel_core::context::Context::current()
        .map(|context| {
            use laravel_core::context::Internals as _;

            context.config().app.debug
        })
        .unwrap_or(false)
}

/// The body of a request, read within its size limit.
enum ReadBody {
    /// The body, and the request rebuilt around a cheap clone of it so the session and the
    /// action's services still work.
    Bytes(Box<(bytes::Bytes, Request)>),
    /// How large the body was, when it passed the limit.
    TooLarge { size: usize },
    /// The status to answer with when the body could not be read.
    Unreadable(StatusCode),
}

/// Reads the request's body, keeping the request usable for the components that follow.
async fn read_body(request: Request, limit: usize) -> Result<ReadBody, Response> {
    use http_body_util::BodyExt as _;

    let (parts, body) = request.into_http().into_parts();
    let collected = body.collect().await;

    let Ok(collected) = collected else {
        return Ok(ReadBody::Unreadable(StatusCode::BAD_REQUEST));
    };

    let bytes = collected.to_bytes();
    if bytes.len() > limit {
        return Ok(ReadBody::TooLarge { size: bytes.len() });
    }

    let rebuilt = Request::from_http(http_request(parts, bytes.clone()));

    Ok(ReadBody::Bytes(Box::new((bytes, rebuilt))))
}

/// Rebuilds the HTTP request around a clone of its body, without copying the bytes.
fn http_request(
    parts: laravel::axum::http::request::Parts,
    bytes: bytes::Bytes,
) -> laravel::axum::http::Request<laravel::axum::body::Body> {
    laravel::axum::http::Request::from_parts(parts, laravel::axum::body::Body::from(bytes))
}

/// The page a snapshot was mounted from, when it recorded one.
fn page_of(snapshot: &Snapshot) -> Option<crate::context::PageContext> {
    Some(crate::context::PageContext {
        path: snapshot.memo_value("path")?.as_str()?.to_owned(),
        method: snapshot.memo_value("method")?.as_str()?.to_owned(),
        origin: snapshot.memo_value("origin")?.as_str()?.to_owned(),
    })
}

/// Verifies a snapshot's checksum, enforcing the client's failure allowance once per batch.
async fn verify_checksum(
    registry: &Arc<ComponentRegistry>,
    state: &Arc<LivewireRequest>,
    snapshot: &Snapshot,
) -> Result<(), LivewireError> {
    let _ = registry;

    let ip = state
        .http_request()
        .map(|request| request.ip().to_string())
        .unwrap_or_else(|| "unknown".to_owned());

    if state.first_checksum_check() {
        checksum::ensure_allowed(&ip).await?;
    }

    match checksum::verify_or_error(snapshot, &app_key()?) {
        Ok(()) => Ok(()),
        Err(error) => {
            checksum::record_failure(&ip).await.ok();
            Err(error)
        }
    }
}

/// The application's encryption key, which signs and verifies snapshots.
fn app_key() -> Result<Vec<u8>, LivewireError> {
    use laravel_core::context::Internals as _;

    let context = laravel_core::context::Context::current().ok_or_else(|| {
        LivewireError::MalformedPayload("Livewire needs the application to sign a snapshot".to_owned())
    })?;

    let encrypter = context
        .encrypter()
        .map_err(|error| LivewireError::MalformedPayload(format!("the application's key is invalid: {error}")))?;

    Ok(encrypter.key().to_vec())
}

/// An empty response with a status, which the protocol's rejections use.
fn empty(status: StatusCode) -> Response {
    Response::new("").with_status(status)
}

#[cfg(test)]
mod tests {
    use super::is_json_content_type;

    #[test]
    fn only_a_json_media_type_passes() {
        assert!(is_json_content_type("application/json"));
        assert!(is_json_content_type("application/json; charset=utf-8"));
        assert!(is_json_content_type("APPLICATION/JSON"));
        assert!(is_json_content_type("application/ld+json"));

        assert!(!is_json_content_type("multipart/form-data; boundary=b/json"));
        assert!(!is_json_content_type("text/json"));
        assert!(!is_json_content_type("application/json-seq"));
        assert!(!is_json_content_type("application/+json"));
        assert!(!is_json_content_type("json"));
    }
}
