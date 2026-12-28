//! Mounting, rendering, and updating a component.
//!
//! The order is upstream's, and it is what the browser depends on: a component boots, initializes,
//! mounts, boots again, renders, dehydrates, and is destroyed; an update verifies the snapshot,
//! rebuilds the component, applies the properties, runs the calls, then renders again unless an
//! action or a redirect said not to.

use std::sync::Arc;

use laravel::http::Request;
use serde_json::{Map, Value};

use crate::checksum;
use crate::component::{ActionResultKind, Call, Component, ComponentContext, ComponentView, Params, WireField};
use crate::context::{Child, ComponentState, Download, IslandPhase, IslandTarget, LivewireRequest};
use crate::error::LivewireError;
use crate::hooks::HookEvent;
use crate::html;
use crate::registry::ComponentRegistry;
use crate::snapshot::Snapshot;

/// What a mount or an update produced.
#[derive(Debug, Clone)]
pub struct Rendered {
    /// The component's instance ID.
    pub id: String,
    /// The component's registered name.
    pub name: String,
    /// The component's markup, with its wire attributes injected.
    pub html: String,
    /// The signed snapshot the browser sends back next time.
    pub snapshot: Snapshot,
    /// What the browser should do besides replacing the markup.
    pub effects: Map<String, Value>,
}

/// What one component's update produced.
#[derive(Debug, Clone)]
pub struct Updated {
    /// The new signed snapshot, or `None` when the component asked to skip its render.
    pub snapshot: Option<Snapshot>,
    /// What the browser should do with the response.
    pub effects: Map<String, Value>,
    /// Whether the browser should leave the component alone, as an unchanged reactive child asks.
    pub skip: bool,
    /// The frames the component streamed while it ran, which the response sends before its payload.
    pub frames: Vec<Value>,
}

/// The request's Livewire state, created here when the caller has none, as a unit test does.
fn state() -> Arc<LivewireRequest> {
    LivewireRequest::current().unwrap_or_default()
}

/// The request being handled, for an action that reads the signed-in user or a service.
fn current_request(request: &Arc<LivewireRequest>) -> Option<Arc<Request>> {
    request.http_request()
}

/// Mounts the component `name`, and renders it to the markup the page embeds.
///
/// # Errors
///
/// Fails when the component is not registered, when a hook fails, or when the view renders no
/// single root element.
pub fn mount(
    registry: &Arc<ComponentRegistry>,
    name: &str,
    params: Params,
    key: Option<String>,
    attributes: Map<String, Value>,
) -> Result<Rendered, LivewireError> {
    let request = state();
    let http = current_request(&request);

    mount_with(registry, name, params, key, attributes, &request, http, None)
}

/// Mounts a component within the caller's request state, which a nested render shares.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the key is forwarded into the snapshot the caller keeps"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the mount pipeline takes the request, the HTTP request, and the parent memo"
)]
fn mount_with(
    registry: &Arc<ComponentRegistry>,
    name: &str,
    params: Params,
    key: Option<String>,
    attributes: Map<String, Value>,
    request: &Arc<LivewireRequest>,
    http_request: Option<Arc<Request>>,
    parent_memo: Option<(&str, &str)>,
) -> Result<Rendered, LivewireError> {
    let fields = registry
        .wire_fields(name)
        .ok_or_else(|| LivewireError::ComponentNotFound { name: name.to_owned() })?;

    let mut component = registry
        .instantiate(name)
        .ok_or_else(|| LivewireError::ComponentNotFound { name: name.to_owned() })?;

    let id = laravel::str::random(20);
    let (params, slots) = take_slots(params);
    let (component_params, forwarded) = separate(params, fields, attributes);

    // A `wire:model` on a component tag binds one modelable field to the parent's value.
    let binding = wire_model(&forwarded).and_then(|(directive, outer)| {
        let inner = modelable_field(registry, name)?;
        let value = request
            .mounting()
            .and_then(|parent| request.read(&parent, |state| path_value(&state.wire_data, &outer)))
            .flatten();

        Some(Binding {
            inner,
            outer,
            directive,
            value,
        })
    });

    request.register(
        &id,
        ComponentState {
            name: name.to_owned(),
            ..ComponentState::default()
        },
    );

    hydrate_query(&mut *component, fields);

    let mut context =
        ComponentContext::mounting(id.clone(), name.to_owned(), http_request).with_registry(Arc::clone(registry));

    if let Some((parent, key)) = parent_memo {
        context.memo.insert(
            "parent".to_owned(),
            Value::Array(vec![Value::from(parent.to_owned()), Value::from(key.to_owned())]),
        );
    }

    // A modelable child records its link to the parent's value, which the client keeps in the
    // snapshot and the render turns into Alpine directives.
    if let Some(binding) = &binding {
        let mut bindings = Map::new();
        bindings.insert(binding.outer.clone(), Value::from(binding.inner.clone()));
        let mut directives = Map::new();
        directives.insert(
            binding.directive.clone(),
            Value::from(format!("$parent.{}", binding.outer)),
        );
        context
            .memo
            .insert("bindings".to_owned(), Value::Object(bindings.clone()));
        context
            .memo
            .insert("bindingsDirectives".to_owned(), Value::Object(directives.clone()));
        request.change(&id, |state| {
            state.bindings = bindings;
            state.bindings_directives = directives;
        });
    }
    context.request_metadata = forwarded.clone();
    let locale = registry.config().locale.clone();
    request.set_locale(locale.clone());
    context.memo.insert("locale".to_owned(), Value::from(locale));

    // The page this component renders on is part of the snapshot, so an update can replay the
    // route it was mounted from.
    if let Some(page) = request.page() {
        context.memo.insert("path".to_owned(), Value::from(page.path));
        context.memo.insert("method".to_owned(), Value::from(page.method));
        context.memo.insert("origin".to_owned(), Value::from(page.origin));
    }

    // A slot is content the parent renders, not component state: it is kept out of `data` so the
    // snapshot does not carry it, and out of the mount params so no field can claim it.
    if !slots.is_empty() {
        context.memo.insert("slots".to_owned(), Value::Object(slots.clone()));
    }

    registry.run_hooks(&HookEvent::BeforeMount { name });

    // A lazy (or deferred) component renders its placeholder first: the browser fires
    // `wire:init="__lazyLoad"` and the update that follows renders the real view.
    let lazy = {
        let options = component.class_options();
        options.lazy || options.defer
    };
    if lazy {
        context.memo.insert("lazyLoaded".to_owned(), Value::Bool(false));
    }

    let html = {
        let _mounting = request.push_mounting(&id);

        component.boot()?;
        component.initialize(&mut context)?;
        component.mount(component_params, &mut context)?;

        // A mount redirect on a page request becomes an HTTP redirect from the response
        // middleware; on the update endpoint it stays an effect.
        let mount_redirect = if request.is_update_route() {
            None
        } else {
            context
                .effects
                .get("redirect")
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        if let Some(url) = &mount_redirect {
            request.set_mount_redirect(url.clone());
        }

        // The parent's value wins over the child's default for the first render.
        if let Some(binding) = &binding
            && let Some(value) = &binding.value
        {
            component.set_field(&binding.inner, value.clone())?;
        }

        component.booted()?;

        let listeners: Vec<Value> = component
            .listeners()
            .iter()
            .map(|listener| Value::from(listener.event))
            .collect();
        if !listeners.is_empty() {
            context.add_effect("listeners", Value::Array(listeners));
        }

        let dispatches: Vec<Value> = component
            .dispatches()
            .iter()
            .map(|listener| Value::from(listener.event))
            .collect();
        if !dispatches.is_empty() {
            context.add_effect("dispatches", Value::Array(dispatches));
        }

        if lazy {
            // The placeholder must be one root element, because the wire attributes are injected
            // into it; the browser replaces its contents when the component loads. Upstream's
            // default placeholder is the same empty root: slot content is stored in the snapshot
            // at mount. A configured `component_placeholder` view replaces the root and receives the
            // forwarded attributes and the slot, as upstream forwards them.
            render_placeholder(registry, name, &context.request_metadata, &slots)?
        } else if mount_redirect.is_some() {
            // The response middleware replaces the whole answer with the redirect; skip the view.
            String::from("<div></div>")
        } else {
            request.change(&context.id, |state| state.island_phase = IslandPhase::Mount);
            render_component(
                registry,
                &*component,
                &context.id,
                name,
                request,
                &slots,
                &context.request_metadata,
            )?
        }
    };

    component.dehydrate(&mut context)?;
    let mount_id = context.id.clone();
    script_effects(request, &mount_id, &mut context);

    if let Some(url) = query_effect(fields) {
        context.add_effect("url", Value::Object(url));
    }
    class_effects(
        &*component,
        name,
        &mut context,
        &ModuleMoment::Mounted { placeholder: lazy },
    );

    emit_slot_fragments(request, &id, &mut context);

    let snapshot = snapshot_for(registry, &*component, &id, name, request, &context, &forwarded)?;

    component.destroy();

    let mut attributes = vec![
        ("wire:id".to_owned(), id.clone()),
        ("wire:name".to_owned(), name.to_owned()),
    ];
    if let Some(key) = &key {
        attributes.push(("wire:key".to_owned(), key.clone()));
    }
    if let Some(binding) = &binding {
        attributes.push((binding.directive.clone(), format!("$parent.{}", binding.outer)));
        attributes.push(("x-modelable".to_owned(), format!("$wire.{}", binding.inner)));
    }
    if lazy {
        attributes.push(("wire:init".to_owned(), "__lazyLoad".to_owned()));
    }
    attributes.push(("wire:snapshot".to_owned(), snapshot.encode()));
    attributes.push(("wire:effects".to_owned(), encode_effects(&context.effects)?));

    // A component that writes its own `wire:key` keeps it: injecting a second one would make the
    // element's attributes invalid.
    attributes.retain(|(name, _)| !first_tag_declares(&html, name));

    let html = html::insert_attributes(&html, &attributes)?;

    registry.run_hooks(&HookEvent::Mount { name, id: &id });

    Ok(Rendered {
        id,
        name: name.to_owned(),
        html,
        snapshot,
        effects: context.effects,
    })
}

/// The slot content a `Params` carries, by name.
fn slots_of(params: &Params) -> Map<String, Value> {
    let Params::Named(names) = params else {
        return Map::new();
    };

    ["slot", "slots"]
        .into_iter()
        .filter_map(|slot| names.get(slot).map(|content| (slot.to_owned(), content.clone())))
        .collect()
}

/// A slot's content wrapped in the markers the browser's `renderSlot` reads, naming the component
/// whose element holds it.
fn slot_fragment(id: &str, name: &str, content: &str) -> String {
    let metadata = format!("type=slot|name={name}|token={name}|id={id}");

    format!("<!--[if FRAGMENT:{metadata}]><![endif]-->{content}<!--[if ENDFRAGMENT:{metadata}]><![endif]-->")
}

/// Splits the slot content a parent passed out of the mount params.
///
/// `slot` is the paired tag's content and `slots` holds named ones; neither is a component field,
/// so neither reaches `mount` or the snapshot's `data`.
fn take_slots(params: Params) -> (Params, Map<String, Value>) {
    let Params::Named(mut names) = params else {
        return (params, Map::new());
    };

    let mut slots = Map::new();
    for name in ["slot", "slots"] {
        if let Some(content) = names.remove(name) {
            slots.insert(name.to_owned(), content);
        }
    }

    (Params::Named(names), slots)
}

/// Hands the slots this component stubbed a child with to the browser, which morphs them inside the
/// child's element instead of re-rendering the child.
fn emit_slot_fragments(request: &Arc<LivewireRequest>, id: &str, context: &mut ComponentContext) {
    let fragments = request
        .read(id, |state| state.slot_fragments.clone())
        .unwrap_or_default();

    if !fragments.is_empty() {
        context.add_effect(
            "slotFragments",
            Value::Array(fragments.into_iter().map(Value::from).collect()),
        );
    }
}

/// The origin an update came from: the page it was sent by, when it names one, or the host it was
/// addressed to.
fn origin_of(request: &Request) -> String {
    request.header("origin").map_or_else(|| request.origin(), str::to_owned)
}

/// Whether an update can be answered with `skip` instead of a render.
///
/// Upstream's rule: a child whose parent rendered it this request, whose props are all unchanged,
/// whose calls are only `$commit`, and which holds no bindings needs no render at all.
#[must_use]
pub fn should_skip(
    registry: &Arc<ComponentRegistry>,
    snapshot: &Snapshot,
    updates: &Map<String, Value>,
    calls: &[Call],
) -> bool {
    if !updates.is_empty() || calls.is_empty() {
        return false;
    }

    if !calls.iter().all(|call| call.method == "$commit") {
        return false;
    }

    let Ok(id) = snapshot.id() else { return false };

    let props: Vec<&str> = snapshot
        .memo_value("props")
        .and_then(Value::as_array)
        .map(|names| names.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if props.is_empty() {
        return false;
    }

    if snapshot
        .memo_value("bindings")
        .and_then(Value::as_object)
        .is_some_and(|bindings| !bindings.is_empty())
    {
        return false;
    }

    let _ = registry;
    let request = state();
    let Some(provided) = request.read(id, |state| state.provided_props.clone()).flatten() else {
        return false;
    };

    props.iter().all(|name| snapshot.data.get(*name) == provided.get(*name))
}

/// Mounts a component that another component's template renders, and records it on its parent.
///
/// # Errors
///
/// Fails as [`mount`] does.
/// A modelable child's link to the parent's value.
struct Binding {
    /// The child's field.
    inner: String,
    /// The parent's dot path.
    outer: String,
    /// The directive the parent wrote, such as `wire:model` or `wire:model.live`.
    directive: String,
    /// The parent's value when the child mounts.
    value: Option<Value>,
}

/// The child field a `modelable` attribute marks, which is the one a binding names.
fn modelable_field(registry: &Arc<ComponentRegistry>, name: &str) -> Option<String> {
    let fields = registry.wire_fields(name)?;

    for field in fields {
        if field.modelable {
            return Some(field.name.to_owned());
        }
    }

    None
}

/// The `wire:model*` attribute a parent wrote on a child, if any.
fn wire_model(attributes: &Map<String, Value>) -> Option<(String, String)> {
    find_wire_model(attributes.iter())
}

/// The same from the named params a component tag lowers into.
fn wire_model_param(params: &Params) -> Option<(String, String)> {
    match params {
        Params::Named(names) => find_wire_model(names.iter()),
        Params::List(_) => None,
    }
}

fn find_wire_model<'a>(entries: impl Iterator<Item = (&'a String, &'a Value)>) -> Option<(String, String)> {
    entries
        .filter(|(name, _)| name.starts_with("wire:model"))
        .find_map(|(name, value)| value.as_str().map(|outer| (name.clone(), outer.to_owned())))
}

/// The value at a dot path in a component's rendered fields.
fn path_value(data: &Map<String, Value>, path: &str) -> Option<Value> {
    let mut value = data.get(path.split('.').next()?)?.clone();

    for segment in path.split('.').skip(1) {
        value = match value {
            Value::Object(map) => map.get(segment)?.clone(),
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?.clone(),
            _ => return None,
        };
    }

    Some(value)
}

/// Mounts a child within the caller's request state, and records it under its parent.
pub fn mount_child(
    registry: &Arc<ComponentRegistry>,
    name: &str,
    params: Params,
    key: Option<String>,
    attributes: Map<String, Value>,
) -> Result<String, LivewireError> {
    let request = state();
    let parent = request.rendering();

    let key = match (parent.as_deref(), key) {
        (Some(parent), None) => Some(next_child_key(&request, parent, name)),
        (_, key) => key,
    };

    let binding = wire_model_param(&params)
        .or_else(|| wire_model(&attributes))
        .and_then(|(directive, outer)| {
            let inner = modelable_field(registry, name)?;
            let value = parent
                .as_deref()
                .and_then(|parent| request.read(parent, |state| path_value(&state.wire_data, &outer)))
                .flatten();

            Some(Binding {
                inner,
                outer,
                directive,
                value,
            })
        });

    // A parent that renders the same child twice in one request embeds the first render's element
    // again instead of mounting the child a second time. A child the previous snapshot recorded
    // keeps its ID, so the render records the stub it already has.
    let existing = match (parent.as_deref(), key.as_deref()) {
        (Some(parent), Some(key)) => request
            .children(parent)
            .into_iter()
            .find(|child| child.key == key)
            .or_else(|| {
                request
                    .previous_children(parent)
                    .into_iter()
                    .find(|child| child.key == key)
            }),
        _ => None,
    };

    if let (Some(parent), Some(key), Some(existing)) = (parent.as_deref(), key.as_deref(), existing) {
        request.add_child(parent, existing.clone());
        request.stub_child(&existing.id, parent, key);
        // The child re-renders only if these differ from what it already holds, so the params the
        // parent passes now are kept for its own payload in this batch.
        if let Params::Named(names) = &params {
            let names = names.clone();
            request.change(&existing.id, |state| state.provided_props = Some(names));
        }

        // The parent's value for this request is the one the child ends with, after its own
        // updates: the browser may have committed the parent after the child in the same batch.
        if let Some(binding) = &binding
            && let Some(value) = &binding.value
        {
            let inner = binding.inner.clone();
            let value = value.clone();
            request.change(&existing.id, |state| {
                state.seed.get_or_insert_with(Map::new).insert(inner, value);
            });
        }

        // The child is not rendered here, so its slot content comes back as a fragment the browser
        // morphs inside the child's element.
        for (slot, content) in slots_of(&params) {
            let fragment = slot_fragment(&existing.id, &slot, content.as_str().unwrap_or_default());
            request.change(parent, |state| state.slot_fragments.push(fragment));
        }

        return Ok(format!(
            "<{tag} wire:id=\"{id}\" wire:name=\"{name}\"{key}></{tag}>",
            tag = existing.tag,
            id = existing.id,
            key = if key.is_empty() {
                String::new()
            } else {
                format!(" wire:key=\"{}\"", html::escape_attribute(key))
            },
        ));
    }

    let http = current_request(&request);
    let parent_memo = parent.as_deref().zip(key.as_deref());
    let rendered = mount_with(
        registry,
        name,
        params,
        key.clone(),
        attributes,
        &request,
        http,
        parent_memo,
    )?;

    if let Some(parent) = parent {
        let tag = first_tag_name(&rendered.html).unwrap_or_else(|| "div".to_owned());
        request.add_child(
            &parent,
            Child {
                key: key.unwrap_or_default(),
                tag,
                id: rendered.id.clone(),
            },
        );
    }

    Ok(rendered.html)
}

/// The markup a lazy component shows before it loads.
fn render_placeholder(
    registry: &Arc<ComponentRegistry>,
    component: &str,
    attributes: &Map<String, Value>,
    slots: &Map<String, Value>,
) -> Result<String, LivewireError> {
    let Some(name) = registry.config().component_placeholder.as_deref() else {
        return Ok(String::from("<div></div>"));
    };

    let mut view = laravel::view::view(name.to_owned(), Value::Object(Map::new()))
        .with_html("attributes", laravel::view::Html::raw(attributes_html(attributes)));
    for (slot, content) in slots {
        view = view.with_html(
            slot.clone(),
            laravel::view::Html::raw(content.as_str().unwrap_or_default().to_owned()),
        );
    }
    view = view.with_html(
        "slot",
        laravel::view::Html::raw(slots.get("slot").and_then(Value::as_str).unwrap_or_default().to_owned()),
    );

    let html = view
        .render()
        .map(|html| html.into_string())
        .map_err(|error| LivewireError::ViewNotFound {
            view: format!("{name}: {error}"),
        })?;

    let roots = html::count_root_elements(&html);
    if roots == 0 {
        return Err(LivewireError::RootTagMissing);
    }
    if roots > 1 {
        return Err(LivewireError::MultipleRootElements {
            name: component.to_owned(),
        });
    }

    Ok(html)
}

/// The forwarded attributes as the `{{ attributes }}` helper prints them.
fn attributes_html(attributes: &Map<String, Value>) -> String {
    let mut html = String::new();
    for (name, value) in attributes {
        if !html.is_empty() {
            html.push(' ');
        }
        html.push_str(name);
        html.push_str("=\"");
        html.push_str(&crate::html::escape_attribute(&attribute_value(value)));
        html.push('"');
    }
    html
}

/// A forwarded value as an HTML attribute value: strings verbatim, everything else as JSON.
fn attribute_value(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        value => value.to_string(),
    }
}

/// A key for a child the template did not give one and the compiler could not key, stable for its
/// position among the children of the same name rendered so far in this render.
fn next_child_key(request: &LivewireRequest, parent: &str, name: &str) -> String {
    let prefix = format!("{name}-");
    let position = request
        .children(parent)
        .iter()
        .filter(|child| {
            child
                .key
                .strip_prefix(&prefix)
                .is_some_and(|position| !position.is_empty() && position.bytes().all(|byte| byte.is_ascii_digit()))
        })
        .count();

    format!("{prefix}{position}")
}

/// Renders one component's view to markup.
fn render_component(
    registry: &Arc<ComponentRegistry>,
    component: &dyn Component,
    id: &str,
    name: &str,
    request: &Arc<LivewireRequest>,
    slots: &Map<String, Value>,
    attributes: &Map<String, Value>,
) -> Result<String, LivewireError> {
    let view = component.render()?;

    let mut data = Map::new();
    if let Some(locale) = request.locale() {
        data.insert("locale".to_owned(), Value::from(locale));
    }
    component.render_values(&mut data);
    data.remove("__meta__");
    data.extend(component.computed_values(id));
    // The template's `error(field)` helper reads this, so a failed validation is visible in the
    // server-rendered markup as it is in `$errors`.
    if let Some(errors) = request
        .read(id, |state| state.errors.clone())
        .filter(|errors| !errors.is_empty())
    {
        data.insert("livewire_errors".to_owned(), Value::Object(errors));
    }

    // The fields this render sees are what a modelable child's binding reads from.
    request.change(id, |state| {
        state.wire_data = data.clone();
        state.island_rendered = false;
    });

    let _rendering = request.push_rendering(id);

    let html = render_view_of(registry, &view, data, slots, id, &attributes_html(attributes))?;

    // An island-only render answers with fragment markers, not the component's single root.
    if request.read(id, |state| state.island_rendered).unwrap_or(false) {
        return Ok(html);
    }

    let roots = html::count_root_elements(&html);
    if roots == 0 {
        return Err(LivewireError::RootTagMissing);
    }
    if roots > 1 {
        return Err(LivewireError::MultipleRootElements { name: name.to_owned() });
    }

    Ok(html)
}

/// Renders a component's view, whether it names a template or carries its own source.
///
/// # Errors
///
/// Fails when the view cannot be found or rendered.
pub fn render_view(
    registry: &Arc<ComponentRegistry>,
    view: &ComponentView,
    data: Map<String, Value>,
) -> Result<String, LivewireError> {
    render_view_with(registry, view, data, &Map::new())
}

/// Renders a component's view with `markup` marked safe, which is how a slot renders as elements
/// rather than as text.
fn render_view_with(
    registry: &Arc<ComponentRegistry>,
    view: &ComponentView,
    data: Map<String, Value>,
    markup: &Map<String, Value>,
) -> Result<String, LivewireError> {
    render_view_of(registry, view, data, markup, "", "")
}

/// Renders `view` for the component `id`, whose slots are marked as fragments of its element.
fn render_view_of(
    registry: &Arc<ComponentRegistry>,
    view: &ComponentView,
    data: Map<String, Value>,
    markup: &Map<String, Value>,
    id: &str,
    attributes: &str,
) -> Result<String, LivewireError> {
    // Every slot is wrapped once, so a named and an inline view both carry the markers the browser
    // needs to morph it in place.
    let mut wrapped: Map<String, Value> = markup
        .iter()
        .map(|(slot, html)| {
            (
                slot.clone(),
                Value::from(slot_fragment(id, slot, html.as_str().unwrap_or_default())),
            )
        })
        .collect();

    // Blade always defines the default slot, even when the tag carried no content. A child view
    // that prints `{{ slot }}` must see an empty value rather than an undefined one.
    wrapped.entry("slot".to_owned()).or_insert_with(|| Value::from(""));

    match view {
        ComponentView::Named(name) => {
            let name = resolve_view_name(registry, name);
            let mut page = laravel::view::view(name.clone(), Value::Object(data));
            for (slot, html) in &wrapped {
                page = page.with_html(
                    slot.clone(),
                    laravel::view::Html::raw(html.as_str().unwrap_or_default()),
                );
            }

            page = page.with_html("attributes", laravel::view::Html::raw(attributes.to_owned()));

            page.render()
                .map(|html| html.into_string())
                .map_err(|error| LivewireError::ViewNotFound {
                    view: format!("{name}: {error}"),
                })
        }
        ComponentView::Inline { source, data: extra } => {
            let mut data = data;
            data.extend(extra.clone());
            let mut markup = wrapped;
            markup.insert("attributes".to_owned(), Value::String(attributes.to_owned()));
            crate::engine::render_inline_with(registry, source, &data, &markup)
        }
    }
}

/// The view name to render: the named one when it exists, else its `⚡` spelling.
///
/// Upstream's finder accepts either file name, so a component whose default view is
/// `livewire.counter` renders `resources/views/livewire/⚡counter.livewire` when that is the file
/// present. An existing plain view always wins, so adding the emoji never changes a working view.
///
/// A non-namespaced component view is also searched through each configured
/// `component_locations` root, in order, before the framework's own view root; a namespaced view
/// resolves through `component_namespaces`, which the provider registered with the framework's
/// views.
fn resolve_view_name(registry: &ComponentRegistry, name: &str) -> String {
    let candidates = view_candidates(name);

    if !name.contains("::") {
        for index in 0..registry.config().component_locations.len() {
            let namespace = crate::config::component_location_namespace(index);
            for candidate in &candidates {
                let scoped = format!("{namespace}::{candidate}");
                if laravel::view::exists(&scoped) {
                    return scoped;
                }
            }
        }
    }

    for candidate in candidates {
        if laravel::view::exists(&candidate) {
            return candidate;
        }
    }

    name.to_owned()
}

/// The names a view may be written as, in the order upstream's finder tries them.
///
/// Besides the name and its `⚡` spelling, a view component may live in a directory as `index` or
/// under its own name, and the file in either form may carry the emoji.
fn view_candidates(name: &str) -> Vec<String> {
    let mut candidates = vec![name.to_owned()];

    if let Some(variant) = crate::registry::emoji_variant(name) {
        candidates.push(variant);
    }

    let start = name
        .rfind('.')
        .map_or_else(|| name.rfind("::").map_or(0, |index| index + 2), |index| index + 1);
    let (prefix, leaf) = name.split_at(start);
    let leaf = crate::registry::without_emoji(leaf);

    if !leaf.is_empty() && leaf != "index" {
        candidates.push(format!("{prefix}{leaf}.index"));
        candidates.push(format!("{prefix}{leaf}.⚡index"));
        candidates.push(format!("{prefix}{leaf}.{leaf}"));
        candidates.push(format!("{prefix}{leaf}.⚡{leaf}"));
        // Upstream's multi-file directory forms: the counting emoji may name the directory, and
        // the view may sit in an `index` or self-named directory beneath it.
        candidates.push(format!("{prefix}⚡{leaf}.{leaf}"));
        candidates.push(format!("{prefix}{leaf}.⚡index.index"));
        candidates.push(format!("{prefix}{leaf}.⚡{leaf}.{leaf}"));
        candidates.push(format!("{prefix}{leaf}.index.index"));
        candidates.push(format!("{prefix}{leaf}.{leaf}.{leaf}"));
    }

    candidates
}

/// Reads the page's query string into the fields that follow it, and remembers what it held.
///
/// Upstream's `SupportQueryString` binds these fields on mount, so `?q=abc` is the component's
/// starting value rather than something the browser has to send.
fn hydrate_query(component: &mut dyn Component, fields: &[WireField]) {
    let Some(query) = page_query() else {
        return;
    };

    for field in fields {
        let Some(binding) = field.url else {
            continue;
        };
        let key = binding.as_name.unwrap_or(field.name);

        let Some(value) = query_get(&query, key) else {
            continue;
        };

        match value {
            Value::String(raw) => {
                // A bare query value is a string, but the field may be a number or a boolean, so
                // the value is read as JSON first, except `null`, which upstream treats as an
                // invalid JSON value and keeps as text. When the field refuses the JSON reading,
                // the raw text is tried without the wire coercion that turns empty into `None`.
                let parsed = serde_json::from_str::<Value>(&raw)
                    .ok()
                    .filter(|value| !value.is_null());
                let read = parsed.is_some_and(|value| component.set_query_field(field.name, value).is_ok());
                if !read {
                    let _ = component.set_query_field(field.name, Value::String(raw));
                }
            }
            value => {
                let merged = if value.is_object() || value.is_array() {
                    let mut current = Map::new();
                    component.dehydrate_fields(&mut current);

                    if let Some(original) = current.get(field.name)
                        && ((original.is_object() && value.is_object()) || (original.is_array() && value.is_array()))
                    {
                        merge_query_value(original.clone(), value)
                    } else {
                        value
                    }
                } else {
                    value
                };
                let _ = component.set_query_field(field.name, merged);
            }
        }
    }
}

/// Merges decoded query objects or arrays over a field's default value, upstream's partial merge.
fn merge_query_value(original: Value, decoded: Value) -> Value {
    match (original, decoded) {
        (Value::Object(mut original), Value::Object(decoded)) => {
            for (key, value) in decoded {
                let merged = match original.remove(&key) {
                    Some(existing)
                        if (existing.is_object() && value.is_object()) || (existing.is_array() && value.is_array()) =>
                    {
                        merge_query_value(existing, value)
                    }
                    _ => value,
                };
                original.insert(key, merged);
            }
            Value::Object(original)
        }
        (Value::Array(mut original), Value::Array(decoded)) => {
            for (index, value) in decoded.into_iter().enumerate() {
                if let Some(existing) = original.get_mut(index) {
                    if (existing.is_object() && value.is_object()) || (existing.is_array() && value.is_array()) {
                        let current = std::mem::replace(existing, Value::Null);
                        *existing = merge_query_value(current, value);
                    } else {
                        *existing = value;
                    }
                } else {
                    original.push(value);
                }
            }
            Value::Array(original)
        }
        (_, decoded) => decoded,
    }
}

/// The page's query string, decoded into a nested value, or `None` outside a request.
///
/// An update request has no query of its own, so the page's query comes from the `Referer` header
/// the browser sent with it, which is what upstream reads. On a page request that header names the
/// page the visitor came from, so the request's own query is the one to read.
fn page_query() -> Option<Value> {
    use laravel_core::context::Internals as _;

    let context = laravel_core::context::Context::current()?;
    let request = context.request()?;

    let query = if state().is_update_route() {
        let referer = request.referer()?;
        let (_, query) = referer.split_once('?')?;
        query.split('#').next().unwrap_or_default().to_owned()
    } else {
        request.query().to_owned()
    };

    parse_query(&query)
}

/// A key part of a bracketed query parameter.
enum QuerySegment {
    /// A named object key.
    Named(String),
    /// `[]`, which appends the next numeric index.
    Append,
}

/// Parses a query string into nested objects and arrays, with later values replacing earlier ones.
fn parse_query(query: &str) -> Option<Value> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(query).ok()?;
    let mut root = Map::new();

    for (key, value) in pairs {
        let Some(segments) = query_segments(&key) else {
            continue;
        };
        insert_query(&mut root, &segments, value);
    }

    let root = root
        .into_iter()
        .map(|(key, value)| (key, convert_query_value(value)))
        .collect();

    Some(Value::Object(root))
}

/// Splits `form[search]` into its named path, and `tags[]` into an append segment.
fn query_segments(key: &str) -> Option<Vec<QuerySegment>> {
    let Some(open) = key.find('[') else {
        return Some(vec![QuerySegment::Named(key.to_owned())]);
    };
    let base = &key[..open];
    if base.is_empty() {
        return None;
    }

    let mut segments = vec![QuerySegment::Named(base.to_owned())];
    let mut rest = &key[open..];

    while let Some(stripped) = rest.strip_prefix('[') {
        let close = stripped.find(']')?;
        let segment = &stripped[..close];
        segments.push(if segment.is_empty() {
            QuerySegment::Append
        } else {
            QuerySegment::Named(segment.to_owned())
        });
        rest = &stripped[close + 1..];
    }

    rest.is_empty().then_some(segments)
}

/// Writes one decoded query value into the tree, appending `[]` entries after the highest index.
fn insert_query(map: &mut Map<String, Value>, segments: &[QuerySegment], value: String) {
    let Some((first, rest)) = segments.split_first() else {
        return;
    };

    let key = match first {
        QuerySegment::Named(name) => name.clone(),
        QuerySegment::Append => {
            let next = map
                .keys()
                .filter_map(|key| key.parse::<usize>().ok())
                .filter_map(|index| index.checked_add(1))
                .max()
                .unwrap_or(0);
            next.to_string()
        }
    };

    if rest.is_empty() {
        map.insert(key, Value::String(value));
        return;
    }

    let entry = map.entry(key).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let Value::Object(child) = entry {
        insert_query(child, rest, value);
    }
}

/// Converts a numeric-keyed query map into a JSON array when it is a zero-based run.
fn convert_query_value(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };

    let converted: Vec<(String, Value)> = map
        .into_iter()
        .map(|(key, value)| (key, convert_query_value(value)))
        .collect();

    let mut slots: Vec<Option<Value>> = vec![None; converted.len()];
    let mut is_list = !converted.is_empty();
    for (key, value) in &converted {
        match key.parse::<usize>() {
            Ok(index) if index < slots.len() && slots[index].is_none() => slots[index] = Some(value.clone()),
            _ => {
                is_list = false;
                break;
            }
        }
    }

    if is_list {
        Value::Array(slots.into_iter().map(|slot| slot.unwrap_or(Value::Null)).collect())
    } else {
        Value::Object(converted.into_iter().collect())
    }
}

/// Reads a dotted key from the parsed query, checking a literal dotted key before traversing.
fn query_get(query: &Value, key: &str) -> Option<Value> {
    let root = query.as_object()?;

    if let Some(value) = root.get(key) {
        return Some(value.clone());
    }

    let mut segments = key.split('.');
    let first = segments.next()?;
    let mut current = root.get(first)?;

    for segment in segments {
        current = match current {
            Value::Object(map) => map.get(segment)?,
            Value::Array(list) => list.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }

    Some(current.clone())
}

/// The `url` effect: one descriptor per field that follows the query string.
///
/// The browser owns the URL. It reads each property's value from the component and writes the query
/// string itself, so the server sends only the descriptor: the key to write, whether a change
/// pushes a history entry or replaces it, whether the key stays in the URL at its default, and
/// which keys to leave out. Upstream sends it once, when the component mounts.
fn query_effect(fields: &[WireField]) -> Option<Map<String, Value>> {
    let mut effect = Map::new();

    for field in fields.iter().filter(|field| field.url.is_some()) {
        let Some(binding) = field.url else {
            continue;
        };

        effect.insert(
            field.name.to_owned(),
            serde_json::json!({
                "as": binding.as_name,
                "use": if binding.push { "push" } else { "replace" },
                "alwaysShow": binding.always_show,
                "except": if binding.except.is_empty() { Value::Null } else { Value::from(binding.except) },
            }),
        );
    }

    (!effect.is_empty()).then_some(effect)
}

/// Resolves a `__dispatch` call to the listener method that handles its event.
///
/// The browser may only dispatch an event the component listens for, and the resolved method still
/// goes through the action allowlist, so a dispatch can never reach a method an ordinary call
/// could not.
fn resolve_event_call(component: &dyn Component, call: Call) -> Result<Call, LivewireError> {
    if call.method != "__dispatch" {
        return Ok(call);
    }

    let event: String = call.params.arg("name", 0)?;
    let params = call
        .params
        .optional::<Value>("params", 1)?
        .unwrap_or(Value::Array(Vec::new()));

    let listener = component
        .listeners()
        .iter()
        .find(|listener| listener.event == event)
        .ok_or_else(|| LivewireError::EventListenerMissing { event: event.clone() })?;

    Ok(Call {
        method: listener.method.unwrap_or(listener.event).to_owned(),
        params: Params::from_json(params)?,
        metadata: call.metadata,
    })
}

/// The keys a memo array carries, as strings.
fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Queues the component's `@script` blocks the browser has not run yet.
fn script_effects(request: &Arc<LivewireRequest>, id: &str, context: &mut ComponentContext) {
    let (scripts, seen) = request
        .read(id, |state| (state.scripts.clone(), state.seen_scripts.clone()))
        .unwrap_or_default();

    let mut effects = Map::new();
    for (key, html) in scripts {
        if !seen.contains(&key) {
            effects.insert(key, Value::from(html));
        }
    }

    if !effects.is_empty() {
        context.add_effect("scripts", Value::Object(effects));
    }
}

/// When a component's JavaScript and CSS modules are announced.
#[derive(Clone, Copy)]
enum ModuleMoment {
    /// The component is mounting; a lazy placeholder announces its styles but not its script.
    Mounted { placeholder: bool },
    /// The component is updating, possibly because its lazy load resumed.
    Updated { lazy_hydrating: bool },
}

/// The effects a component's class options and modules add.
fn class_effects(component: &dyn Component, name: &str, context: &mut ComponentContext, modules_moment: &ModuleMoment) {
    if let Some(transition) = component.class_options().transition {
        context.add_effect("transition", serde_json::json!({"type": transition}));
    }

    // A module is announced with the hash of its modification time, which the browser appends as
    // `?v=` so a changed file busts its cache.
    let modules = crate::modules::Modules::of(name);

    match *modules_moment {
        ModuleMoment::Mounted { placeholder } => {
            if !placeholder && let Some(hash) = modules.script {
                context.add_effect("scriptModule", Value::from(hash));

                // A child mounted inside an update has its script announced by the root component,
                // which is the snapshot the browser receives.
                if let Some(request) = LivewireRequest::current() {
                    request.announce_module(name, hash);
                }
            }

            // A lazy component's placeholder is where its styles land, so they are already present
            // when the real view replaces it.
            if let Some(hash) = modules.style {
                context.add_effect("styleModule", Value::from(hash));
            }

            if let Some(hash) = modules.global_style {
                context.add_effect("globalStyleModule", Value::from(hash));
            }
        }
        ModuleMoment::Updated { lazy_hydrating } => {
            // The first update of a lazy component renders its real view, which may import a
            // module the placeholder did not.
            if lazy_hydrating && let Some(hash) = modules.script {
                context.add_effect("scriptModule", Value::from(hash));
            }

            flush_child_modules(context);
        }
    }
}

/// Announces the script modules of components that mounted while this component updated.
fn flush_child_modules(context: &mut ComponentContext) {
    let Some(request) = LivewireRequest::current() else {
        return;
    };

    let modules = request.take_modules();
    if modules.is_empty() {
        return;
    }

    let modules = modules
        .into_iter()
        .map(|(name, hash)| serde_json::json!({"name": name, "hash": hash}))
        .collect();

    context.add_effect("childScriptModules", Value::Array(modules));
}

/// Builds the snapshot the browser round-trips.
fn snapshot_for(
    registry: &Arc<ComponentRegistry>,
    component: &dyn Component,
    id: &str,
    name: &str,
    request: &Arc<LivewireRequest>,
    context: &ComponentContext,
    attributes: &Map<String, Value>,
) -> Result<Snapshot, LivewireError> {
    let mut data = Map::new();
    component.dehydrate_fields(&mut data);

    // A session-backed field renders on the page but never crosses the wire: it is read back from
    // the session, so the snapshot would only duplicate it.
    if let Some(fields) = registry.wire_fields(name) {
        for field in fields.iter().filter(|field| field.session.is_some()) {
            data.remove(field.name);
        }
    }

    let mut memo = Map::new();
    memo.insert("id".to_owned(), Value::from(id));
    memo.insert("name".to_owned(), Value::from(name));

    let children = request.children(id);
    let mut child_map = Map::new();
    for child in children {
        child_map.insert(
            child.key.clone(),
            Value::Array(vec![Value::from(child.tag), Value::from(child.id)]),
        );
    }
    memo.insert("children".to_owned(), Value::Object(child_map));

    memo.insert("release".to_owned(), Value::from(release_token(registry, component)));
    if !attributes.is_empty() {
        memo.insert("attributes".to_owned(), Value::Object(attributes.clone()));
    }

    // The browser reads these three from the snapshot: which actions answer with JSON, which it may
    // send ahead of the others, and whether this component's requests skip the components around it.
    let json = component.json_methods();
    if !json.is_empty() {
        memo.insert(
            "json".to_owned(),
            Value::Array(json.iter().map(|name| Value::from(*name)).collect()),
        );
    }

    let mut asynchronous: Vec<&'static str> = component.async_methods().to_vec();
    asynchronous.extend(json.iter().copied());
    if !asynchronous.is_empty() {
        memo.insert(
            "async".to_owned(),
            Value::Array(asynchronous.iter().map(|name| Value::from(*name)).collect()),
        );
    }

    if component.class_options().isolate {
        memo.insert("isolate".to_owned(), Value::Bool(true));
    }

    // The parent drives these: an update compares them before it decides to render the child at all.
    if let Some(fields) = registry.wire_fields(name) {
        let reactive: Vec<Value> = fields
            .iter()
            .filter(|field| field.reactive)
            .map(|field| Value::from(field.name))
            .collect();

        if !reactive.is_empty() {
            memo.insert("props".to_owned(), Value::Array(reactive));
        }
    }

    // The browser's `$errors` bag reads these, so a field the server rejected keeps its message
    // until the next accepted update.
    if let Some(errors) = request
        .read(id, |state| state.errors.clone())
        .filter(|errors| !errors.is_empty())
    {
        memo.insert("errors".to_owned(), Value::Object(errors));
    }

    // Which `@script` and `@assets` blocks this component has run, including the ones its previous
    // snapshot recorded: the browser keeps them so a later morph never repeats them.
    let (scripts, assets, seen_scripts, seen_assets) = request
        .read(id, |state| {
            (
                state.scripts.clone(),
                state.assets.clone(),
                state.seen_scripts.clone(),
                state.seen_assets.clone(),
            )
        })
        .unwrap_or_default();

    let mut script_keys = seen_scripts;
    for (key, _) in &scripts {
        if !script_keys.contains(key) {
            script_keys.push(key.clone());
        }
    }
    if !script_keys.is_empty() {
        memo.insert(
            "scripts".to_owned(),
            Value::Array(script_keys.iter().map(|key| Value::from(key.as_str())).collect()),
        );
    }

    let mut asset_keys = seen_assets;
    for (key, _) in &assets {
        if !asset_keys.contains(key) {
            asset_keys.push(key.clone());
        }
    }
    if !asset_keys.is_empty() {
        memo.insert(
            "assets".to_owned(),
            Value::Array(asset_keys.iter().map(|key| Value::from(key.as_str())).collect()),
        );
    }

    // Upstream writes every island the component's template declares, in source order, as the
    // client's `memo.islands` list.
    let islands: Vec<Value> = request
        .read(id, |state| state.islands.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|(name, token)| serde_json::json!({ "name": name, "token": token }))
        .collect();
    memo.insert("islands".to_owned(), Value::Array(islands));

    for (key, value) in &context.memo {
        memo.insert(key.clone(), value.clone());
    }

    let mut snapshot = Snapshot {
        data,
        memo,
        checksum: String::new(),
    };

    let key = app_key()?;
    snapshot.checksum = checksum::sign(&snapshot, &key);

    Ok(snapshot)
}

/// The token a redeployment changes: the protocol version, the application's token, and the
/// component's own.
fn release_token(registry: &ComponentRegistry, component: &dyn Component) -> String {
    format!("a-{}-{}", registry.config().release_token, component.release_token())
}

/// The application's encryption key, which signs snapshots.
pub(crate) fn app_key() -> Result<Vec<u8>, LivewireError> {
    let context = laravel_core::context::Context::current().ok_or_else(|| {
        LivewireError::MalformedPayload("Livewire needs the application to sign a snapshot".to_owned())
    })?;

    use laravel_core::context::Internals as _;

    let encrypter = context.encrypter().map_err(|error| {
        LivewireError::MalformedPayload(format!(
            "the application's encryption key is missing or invalid: {error}"
        ))
    })?;

    Ok(encrypter.key().to_vec())
}

/// Serializes the effects the browser reads off the element.
fn encode_effects(effects: &Map<String, Value>) -> Result<String, LivewireError> {
    serde_json::to_string(effects)
        .map_err(|error| LivewireError::MalformedPayload(format!("the effects can't be serialized: {error}")))
}

/// Splits a mount's parameters into the component's props and the HTML attributes it forwards.
fn separate(params: Params, fields: &[WireField], mut attributes: Map<String, Value>) -> (Params, Map<String, Value>) {
    let Params::Named(named) = params else {
        return (params, attributes);
    };

    let mut props = Map::new();
    for (key, value) in named {
        let camel = crate::component::camel_case(&key);

        if is_reserved(&key) || fields.iter().any(|field| field.name == camel) {
            props.insert(camel, value);
        } else {
            attributes.insert(key, value);
        }
    }

    (Params::Named(props), attributes)
}

/// Whether a mount parameter is reserved by the protocol rather than forwarded as an attribute.
fn is_reserved(key: &str) -> bool {
    matches!(key, "lazy" | "defer" | "lazy.bundle" | "defer.bundle" | "wire:ref") || key.starts_with('@')
}

/// Whether the first element already declares `attribute`.
fn first_tag_declares(html: &str, attribute: &str) -> bool {
    let end = html.find('>').unwrap_or(html.len());
    html[..end].contains(&format!("{attribute}="))
}

/// Whether a child's tag name is a plain HTML or custom-element name.
fn valid_child_tag(tag: &str) -> bool {
    let mut characters = tag.chars();
    let Some(first) = characters.next() else {
        return false;
    };

    first.is_ascii_alphabetic() && characters.all(|character| character.is_ascii_alphanumeric() || character == '-')
}

/// Whether a child's instance ID is the format the server generates.
fn valid_child_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-')
}

/// The first element's tag name, which a child's parent records.
fn first_tag_name(html: &str) -> Option<String> {
    let start = html.find('<')?;
    let rest = &html[start + 1..];
    let name: String = rest
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '-')
        .collect();

    (!name.is_empty()).then_some(name)
}

/// Applies one property update, walking a dot path and rejecting one that is too deep.
///
/// # Errors
///
/// Fails when the path names no wire-public field, is deeper than the configured limit, or cannot
/// be assigned.
pub fn apply_update(
    component: &mut dyn Component,
    fields: &[WireField],
    max_depth: Option<usize>,
    path: &str,
    value: Value,
) -> Result<String, LivewireError> {
    let segments: Vec<&str> = path.split('.').collect();
    let root = segments[0];

    let field = fields
        .iter()
        .find(|field| field.name == root)
        .ok_or_else(|| LivewireError::UnknownProperty {
            property: root.to_owned(),
            component: String::new(),
        })?;

    if field.locked {
        return Err(LivewireError::LockedProperty {
            property: root.to_owned(),
            component: String::new(),
        });
    }

    if let Some(max) = max_depth
        && segments.len() > max
    {
        return Err(LivewireError::NestingDepthExceeded {
            path: path.to_owned(),
            max,
        });
    }

    if segments.len() == 1 {
        component.set_field(root, value)?;
        return Ok(root.to_owned());
    }

    // A nested update reads the field, changes the path inside it, and writes the field back: the
    // component's fields are typed, so the change goes through the same setter a root update uses.
    let mut current = Map::new();
    component.dehydrate_fields(&mut current);
    let mut document = current.remove(root).unwrap_or(Value::Null);
    if field.synth == Some("form") {
        document = match document {
            Value::Array(parts) if parts.len() == 2 => parts[0].clone(),
            document => document,
        };
    }

    set_in_place(&mut document, &segments[1..], value)?;
    component.set_field(root, document)?;

    Ok(root.to_owned())
}

/// Sets `path` inside a JSON document the browser sent, treating `__rm__` as a removal.
fn set_in_place(document: &mut Value, path: &[&str], value: Value) -> Result<(), LivewireError> {
    let Some((first, rest)) = path.split_first() else {
        *document = value;
        return Ok(());
    };

    if rest.is_empty() {
        return assign(document, first, value);
    }

    match document {
        Value::Object(map) => {
            let entry = map
                .entry((*first).to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            set_in_place(entry, rest, value)
        }
        Value::Array(values) => {
            let index = array_index(first)
                .ok_or_else(|| LivewireError::MalformedPayload(format!("[{first}] is not an array index")))?;
            let entry = values
                .get_mut(index)
                .ok_or_else(|| LivewireError::MalformedPayload(format!("the array has no index {index}")))?;
            set_in_place(entry, rest, value)
        }
        _ => {
            *document = Value::Object(Map::new());
            set_in_place(document, path, value)
        }
    }
}

/// Assigns or removes one level of a JSON document.
fn assign(document: &mut Value, key: &str, value: Value) -> Result<(), LivewireError> {
    let removal = value.as_str() == Some("__rm__");

    match document {
        Value::Object(map) => {
            if removal {
                map.remove(key);
            } else {
                map.insert(key.to_owned(), value);
            }
            Ok(())
        }
        Value::Array(values) => {
            let index = array_index(key)
                .ok_or_else(|| LivewireError::MalformedPayload(format!("[{key}] is not an array index")))?;
            if removal {
                if index < values.len() {
                    values.remove(index);
                }
            } else if index < values.len() {
                values[index] = value;
            } else {
                values.push(value);
            }
            Ok(())
        }
        _ => {
            *document = Value::Object(Map::new());
            assign(document, key, value)
        }
    }
}

fn array_index(key: &str) -> Option<usize> {
    key.parse::<usize>().ok()
}

/// Reads the download an action asked for, which the response sends instead of markup.
#[must_use]
pub fn download_of(request: &LivewireRequest, id: &str) -> Option<Download> {
    request.read(id, |state| state.download.clone()).flatten()
}

/// Updates a component from its verified snapshot: properties first, then the calls, then a render
/// unless an action or a redirect said to skip it.
///
/// The caller verifies the checksum, because the batch checks the client's failure allowance once
/// however many components it updates.
///
/// # Errors
///
/// Fails on a release-token mismatch, a property the component does not publish or has locked, an
/// unknown action, a denied action, or a failed render.
pub async fn update(
    registry: &Arc<ComponentRegistry>,
    snapshot: &Snapshot,
    updates: Map<String, Value>,
    calls: Vec<Call>,
    http: Option<Arc<Request>>,
) -> Result<Updated, LivewireError> {
    let request = state();
    if let Some(http) = &http {
        request.set_http_request(Arc::clone(http));
    }

    let name = snapshot.name()?.to_owned();
    let id = snapshot.id()?.to_owned();

    let fields = registry
        .wire_fields(&name)
        .ok_or_else(|| LivewireError::ComponentNotFound { name: name.clone() })?;

    let mut component = registry
        .instantiate(&name)
        .ok_or_else(|| LivewireError::ComponentNotFound { name: name.clone() })?;

    let expected = release_token(registry, &*component);
    match snapshot.memo_value("release").and_then(Value::as_str) {
        Some(release) if release == expected => {}
        _ => return Err(LivewireError::ReleaseTokenMismatch),
    }

    // A lazy placeholder may only be driven by its load call until it has mounted its real view.
    if snapshot.memo_value("lazyLoaded").and_then(Value::as_bool) == Some(false) {
        let mut resumed = false;
        for call in &calls {
            if call.method == "__lazyLoad" {
                resumed = true;
            } else if !resumed {
                return Err(LivewireError::CorruptPayload);
            }
        }
        if !resumed || !updates.is_empty() {
            return Err(LivewireError::CorruptPayload);
        }
    }

    if let Some((parent, key)) = request.stubbed_child(&id) {
        let expected = Value::Array(vec![Value::from(parent), Value::from(key)]);
        if snapshot.memo_value("parent") != Some(&expected) {
            return Err(LivewireError::CorruptPayload);
        }
    }

    let parent = snapshot
        .memo_value("parent")
        .and_then(|parent| parent.get(0))
        .and_then(Value::as_str)
        .map(str::to_owned);

    // The parent may already have handed this child its props, and a modelable child its seed;
    // the state entry is kept and only its identity is recorded. A render that skips the template
    // keeps the island list from the snapshot it answers.
    let previous_islands: Vec<(String, String)> = snapshot
        .memo_value("islands")
        .and_then(Value::as_array)
        .map(|islands| {
            islands
                .iter()
                .filter_map(|island| {
                    let name = island.get("name")?.as_str()?.to_owned();
                    let token = island.get("token")?.as_str()?.to_owned();
                    Some((name, token))
                })
                .collect()
        })
        .unwrap_or_default();

    request.change(&id, |state| {
        state.name = name.clone();
        state.parent = parent.clone();
        state.seen_scripts = string_list(snapshot.memo_value("scripts"));
        state.seen_assets = string_list(snapshot.memo_value("assets"));
        state.islands = previous_islands;
    });

    // A snapshot rendered on one origin may not be driven from another, even with a valid
    // checksum: the page it belongs to is where its route context is meaningful.
    if let (Some(snapshot_origin), Some(http)) = (snapshot.memo_value("origin").and_then(Value::as_str), http.as_ref())
        && snapshot_origin != origin_of(http)
    {
        return Err(LivewireError::InvalidRouteContext(format!(
            "the component was mounted on [{snapshot_origin}]"
        )));
    }

    let mut context = ComponentContext::updating(id.clone(), name.clone(), http).with_registry(Arc::clone(registry));

    if request.take_removed_child(&id) {
        context.add_effect("skipRender", Value::Bool(true));
    }

    // A slot is the parent's content: only mount sees it, so the child keeps it in its memo from
    // one snapshot to the next. The update context carries it, and the snapshot builder signs it.
    if let Some(parent) = snapshot.memo_value("parent") {
        context.memo.insert("parent".to_owned(), parent.clone());
    }
    if let Some(slots) = snapshot.memo_value("slots") {
        context.memo.insert("slots".to_owned(), slots.clone());
    }
    if let Some(attributes) = snapshot.memo_value("attributes").and_then(Value::as_object) {
        context.request_metadata = attributes.clone();
    }
    if let Some(locale) = snapshot.memo_value("locale").and_then(Value::as_str) {
        request.set_locale(locale.to_owned());
        context.memo.insert("locale".to_owned(), Value::from(locale));
    }

    // A modelable child keeps its link to the parent across every snapshot.
    if let Some(bindings) = snapshot.memo_value("bindings") {
        context.memo.insert("bindings".to_owned(), bindings.clone());
    }
    if let Some(directives) = snapshot.memo_value("bindingsDirectives") {
        context.memo.insert("bindingsDirectives".to_owned(), directives.clone());
    }

    // The children this component rendered last time are the ones its view will meet again: each
    // becomes a stub in the new markup, keeping its own ID rather than mounting afresh. Only the
    // children this render meets are recorded for the next snapshot. The client may rewrite the
    // child map without invalidating the checksum, so a tag or ID that could leave the stub's
    // markup is refused.
    let mut previous = Vec::new();
    for (key, child) in snapshot.children() {
        let Some(parts) = child.as_array() else {
            continue;
        };
        let (Some(tag), Some(child_id)) = (
            parts.first().and_then(Value::as_str),
            parts.get(1).and_then(Value::as_str),
        ) else {
            continue;
        };
        if !valid_child_tag(tag) || !valid_child_id(child_id) {
            return Err(LivewireError::CorruptPayload);
        }

        previous.push(Child {
            key,
            tag: tag.to_owned(),
            id: child_id.to_owned(),
        });
    }
    request.set_previous_children(&id, previous);

    component.hydrate_legacy_models(&snapshot.data, &mut context).await?;
    component.hydrate_fields(&snapshot.data)?;
    {
        let _guard = request.push_mounting(&id);
        component.boot()?;
        component.initialize(&mut context)?;
        component.hydrate(&mut context)?;
    }

    // A model reference fetches its row before the hooks, the actions, and the render read it.
    component.hydrate_models(&mut context).await?;

    // A reactive prop takes the value its parent passed in this request, so a changed parent
    // resets the child before it renders.
    if let Some(provided) = request.read(&id, |state| state.provided_props.clone()).flatten() {
        for field in fields.iter().filter(|field| field.reactive) {
            if let Some(value) = provided.get(field.name) {
                component.set_field(field.name, value.clone())?;
            }
        }
    }

    registry.run_hooks(&HookEvent::BeforeUpdate { name: &name, id: &id });

    let max_depth = registry.config().payload.max_nesting_depth;
    let mut touched: Vec<String> = Vec::new();

    for (path, value) in &updates {
        let root = path.split('.').next().unwrap_or(path).to_owned();
        component.updating(&root, value, &mut context)?;
        apply_update(&mut *component, fields, max_depth, path, value.clone())?;
        if !touched.contains(&root) {
            touched.push(root);
        }
    }

    for property in &touched {
        component.updated(property, &mut context)?;
    }

    // The parent committed a bound value in this batch; it is the child's final value, whatever
    // the browser sent for the child's own field.
    if let Some(seed) = request.take_seed(&id) {
        for (field, value) in seed {
            component.set_field(&field, value)?;
        }
    }

    // An action that originates inside an island asks for that island's fragment back, not the
    // whole component's markup.
    let islands: Vec<IslandTarget> = calls
        .iter()
        .filter_map(|call| {
            let island = call.metadata.get("island")?.as_object()?;
            let name = island.get("name")?.as_str()?.to_owned();
            let mode = island.get("mode").and_then(Value::as_str).unwrap_or("morph").to_owned();
            let with = island
                .get("with")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();

            Some(IslandTarget { name, mode, with })
        })
        .collect();

    let island_mount = calls.iter().any(|call| call.method == "__lazyLoadIsland");
    let call_count = calls.len();
    let mut returns: Vec<Value> = Vec::with_capacity(call_count);
    let mut returns_meta = Map::new();
    let mut all_calls_are_json = call_count > 0;

    let mut vetoed = false;

    for (index, call) in calls.into_iter().enumerate() {
        let call = resolve_event_call(&*component, call)?;

        // A rejected field stops the rest of the batch for this component, but the response still
        // carries every call's slot and renders the component, so the browser can show the error.
        if vetoed {
            returns.push(Value::Null);
            continue;
        }

        // The upload calls are the runtime's own, not the component's: they answer with effects and
        // never reach an action of the same name.
        if crate::uploads::is_upload_call(&call.method) {
            let outcome = match call.method.as_str() {
                "_startUpload" => crate::uploads::start_upload(&mut context, registry.config(), &call).await?,
                "_finishUpload" => crate::uploads::finish_upload(&mut *component, fields, &mut context, &call)?,
                "_uploadErrored" => crate::uploads::upload_errored(&mut context, &call)?,
                _ => {
                    crate::uploads::remove_upload(&mut *component, fields, &mut context, registry.config(), &call)
                        .await?
                }
            };

            // An upload call never skips the render: the response carries the new field.
            all_calls_are_json = false;
            returns.push(outcome.unwrap_or(Value::Null));
            continue;
        }
        let method = call.method.clone();
        let json = component.action_result_kind(&method) == ActionResultKind::Json;
        all_calls_are_json &= json;

        registry.run_hooks(&HookEvent::BeforeCall {
            name: &name,
            id: &id,
            method: &method,
        });

        if !component.authorize(&method, &context).await? {
            if !json {
                return Err(LivewireError::Unauthorized { method: call.method });
            }

            // A denied JSON action answers the caller with a status instead of failing the batch.
            returns_meta.insert(index.to_string(), serde_json::json!({"status": 403}));
            returns.push(Value::Null);
            continue;
        }

        let outcome = component.call(call, &mut context).await;
        registry.run_hooks(&HookEvent::Call {
            name: &name,
            id: &id,
            method: &method,
        });

        match outcome {
            Ok(value) => {
                // A JSON action that validated records its errors in the batch state; they ride
                // in the call's own slot, as upstream answers them.
                if json
                    && let Some(errors) = request
                        .read(&id, |state| state.errors.clone())
                        .filter(|errors| !errors.is_empty())
                {
                    returns_meta.insert(index.to_string(), serde_json::json!({ "errors": errors }));
                }
                returns.push(value.unwrap_or(Value::Null));
            }
            Err(LivewireError::ValidationFailed { errors }) => {
                // The messages are in the snapshot's memo; a JSON call also answers them in its
                // slot, as upstream does.
                if json {
                    returns_meta.insert(index.to_string(), serde_json::json!({ "errors": errors }));
                }
                returns.push(Value::Null);
                vetoed = true;
            }
            Err(error) => {
                if !json {
                    component.exception(&error, &mut context);
                    return Err(error);
                }

                let status = u16::from(error.status());
                returns_meta.insert(index.to_string(), serde_json::json!({"status": status}));
                returns.push(Value::Null);
            }
        }
    }

    // A call may have written a new key; the reference fetches it before this same response
    // renders, so an element bound to the model shows its row.
    component.hydrate_models(&mut context).await?;

    registry.run_hooks(&HookEvent::Update { name: &name, id: &id });

    // The browser aligns these with the calls it sent, so one entry per call, always.
    context.add_effect("returns", Value::Array(returns));
    if !returns_meta.is_empty() {
        context.add_effect("returnsMeta", Value::Object(returns_meta));
    }

    let config = registry.config();
    let redirecting = context.effects.contains_key("redirect") || context.effects.contains_key("redirectUsingNavigate");
    let skipping = all_calls_are_json
        || context
            .effects
            .get("skipRender")
            .is_some_and(|value| value.as_bool().unwrap_or(false));

    if skipping || (redirecting && !config.render_on_redirect) {
        // The state changed even when the markup does not, so the browser still receives a signed
        // snapshot to keep. Only the render is skipped; a missing snapshot would leave the client
        // parsing `undefined`. No view met the children, so the previous ones stay recorded.
        request.keep_previous_children(&id);
        let next = snapshot_for(
            registry,
            &*component,
            &id,
            &name,
            &request,
            &context,
            &context.request_metadata,
        )?;
        let effects = std::mem::take(&mut context.effects);
        component.destroy();

        return Ok(Updated {
            snapshot: Some(next),
            effects,
            skip: false,
            frames: context.streamed,
        });
    }

    // Resolve async state the template reads — a cached computed value — before the synchronous
    // render computes anything. Model references already resolved in `hydrate_models` above.
    component.resolve_state(&mut context).await?;

    // The slots the parent passed at mount stay available to every later render of the child.
    let slots = snapshot
        .memo_value("slots")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    request.change(&id, |state| {
        state.island_targets = islands.clone();
        state.island_mount = island_mount;
        state.island_phase = IslandPhase::Update;
    });

    let html = {
        let _rendering = request.push_rendering(&id);
        render_component(
            registry,
            &*component,
            &id,
            &name,
            &request,
            &slots,
            &context.request_metadata,
        )?
    };

    // The browser morphs an island's fragment in place, so the whole component's markup would only
    // duplicate that work and disturb the islands around it. An island-only render did not meet
    // the children outside the island, so they stay recorded like a skipped render keeps them.
    let island_rendered = request.read(&id, |state| state.island_rendered).unwrap_or(false);
    if island_rendered {
        request.keep_previous_children(&id);
    } else {
        request.record_removed_children(&id);
    }

    let island_fragments: Vec<Value> = if island_rendered {
        island_fragments(&html).into_iter().map(Value::from).collect()
    } else {
        islands
            .iter()
            .filter_map(|target| {
                fragment_of(&html, "island", &target.name).map(|fragment| fragment_in_mode(fragment, &target.mode))
            })
            .map(Value::from)
            .collect()
    };

    // Persist the computed values this render produced, before the snapshot records the state.
    component.persist_state(&mut context).await?;

    component.dehydrate(&mut context)?;
    script_effects(&request, &id, &mut context);
    let lazy_hydrating = snapshot
        .memo_value("lazyLoaded")
        .and_then(Value::as_bool)
        .is_some_and(|loaded| !loaded);
    class_effects(
        &*component,
        &name,
        &mut context,
        &ModuleMoment::Updated { lazy_hydrating },
    );

    // The first update renders what the mount left out; from then on the component is loaded.
    if snapshot.memo_value("lazyLoaded").is_some() {
        context.memo.insert("lazyLoaded".to_owned(), Value::Bool(true));
    }

    emit_slot_fragments(&request, &id, &mut context);

    let next = snapshot_for(
        registry,
        &*component,
        &id,
        &name,
        &request,
        &context,
        &context.request_metadata,
    )?;

    // The client morphs this markup over the element it already has, and keeps the component only
    // while the root still names it. The snapshot and effects it reads back are the ones it just
    // received, so the attributes must carry them too.
    if island_fragments.is_empty() {
        let mut attributes = vec![
            ("wire:id".to_owned(), id.clone()),
            ("wire:name".to_owned(), name.clone()),
            ("wire:snapshot".to_owned(), next.encode()),
            ("wire:effects".to_owned(), encode_effects(&context.effects)?),
        ];
        if let (Some(bindings), Some(directives)) = (
            snapshot.memo_value("bindings").and_then(Value::as_object),
            snapshot.memo_value("bindingsDirectives").and_then(Value::as_object),
        ) && let (Some((_, inner)), Some((directive, value))) = (bindings.iter().next(), directives.iter().next())
        {
            attributes.push((directive.clone(), value.as_str().unwrap_or_default().to_owned()));
            attributes.push((
                "x-modelable".to_owned(),
                format!("$wire.{}", inner.as_str().unwrap_or_default()),
            ));
        }
        attributes.retain(|(attribute, _)| !first_tag_declares(&html, attribute));

        let html = html::insert_attributes(&html, &attributes)?;
        context.add_effect("html", Value::from(html));
    } else {
        context.add_effect("islandFragments", Value::Array(island_fragments));
    }

    let effects = std::mem::take(&mut context.effects);
    component.destroy();

    Ok(Updated {
        snapshot: Some(next),
        effects,
        skip: false,
        frames: std::mem::take(&mut context.streamed),
    })
}

/// The fragment `html` holds for `kind` named `name`, markers included, as the browser's
/// `renderIsland`/`renderSlot` read it.
///
/// A fragment runs from its `<!--[if FRAGMENT:…]>` opener to the `<!--[if ENDFRAGMENT:…]>` closer
/// with the same metadata, so a nested island ends at its own closer rather than its parent's.
pub(crate) fn fragment_of(html: &str, kind: &str, name: &str) -> Option<String> {
    let mut rest = html;

    while let Some(start) = rest.find("<!--[if FRAGMENT:") {
        let after = &rest[start..];
        let metadata_end = after.find("]>")?;
        let metadata = &after["<!--[if FRAGMENT:".len()..metadata_end];

        let matches = metadata
            .split('|')
            .any(|field| field.strip_prefix("type=") == Some(kind))
            && metadata
                .split('|')
                .any(|field| field.strip_prefix("name=") == Some(name));

        if matches {
            let closer = format!("<!--[if ENDFRAGMENT:{metadata}]>");
            let close_at = rest[start..].find(&closer)? + start;
            let end = close_at + closer.len() + "<![endif]-->".len();

            return Some(rest[start..end].to_owned());
        }

        rest = &rest[start + metadata_end + 2..];
    }

    None
}

/// Every island fragment in `html`, markers included, in document order.
///
/// An island-only render already answers with exactly the targeted fragments, so the update sends
/// them as they are; nested fragments stay inside their parent's markers.
fn island_fragments(html: &str) -> Vec<String> {
    let mut fragments = Vec::new();
    let mut rest = html;

    while let Some(start) = rest.find("<!--[if FRAGMENT:") {
        let after = &rest[start..];
        let Some(metadata_end) = after.find("]>") else {
            break;
        };
        let metadata = &after["<!--[if FRAGMENT:".len()..metadata_end];
        let is_island = metadata
            .split('|')
            .any(|field| field.strip_prefix("type=") == Some("island"));

        if !is_island {
            rest = &rest[start + metadata_end + 2..];
            continue;
        }

        let closer = format!("<!--[if ENDFRAGMENT:{metadata}]>");
        let Some(close_at) = rest[start..].find(&closer) else {
            break;
        };
        let end = start + close_at + closer.len() + "<![endif]-->".len();

        fragments.push(rest[start..end].to_owned());
        rest = &rest[end..];
    }

    fragments
}

/// The same fragment with its markers naming `mode`, which is how `wire:island.append` and
/// `.prepend` reach the browser: the client reads the mode from the fragment it receives.
fn fragment_in_mode(fragment: String, mode: &str) -> String {
    if mode == "morph" {
        return fragment;
    }

    let mut out = String::with_capacity(fragment.len());
    let mut rest = fragment.as_str();

    for marker in ["<!--[if FRAGMENT:", "<!--[if ENDFRAGMENT:"] {
        while let Some(at) = rest.find(marker) {
            let (head, tail) = rest.split_at(at + marker.len());
            out.push_str(head);

            let close = tail.find(']').unwrap_or(tail.len());
            let metadata = &tail[..close];
            out.push_str(
                &metadata
                    .split('|')
                    .map(|field| match field.strip_prefix("mode=") {
                        Some(_) => format!("mode={mode}"),
                        None => field.to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join("|"),
            );
            rest = &tail[close..];
        }
    }

    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::LivewireState as _;
    use crate::{LivewireComponent, component};

    #[derive(Default, LivewireComponent)]
    #[livewire(inline = "<div></div>")]
    struct Nested {
        list: Vec<i32>,
        config: Map<String, Value>,
        title: String,
        #[livewire(locked)]
        id: String,
    }

    #[component]
    impl Nested {}

    fn fields() -> &'static [WireField] {
        Nested::wire_fields()
    }

    #[test]
    fn a_root_update_reaches_its_field() {
        let mut component = Nested::default();

        apply_update(&mut component, fields(), None, "title", Value::from("hi")).expect("updates");

        assert_eq!(component.title, "hi");
    }

    #[test]
    fn a_dotted_update_reaches_inside_an_array() {
        let mut component = Nested {
            list: vec![1, 2],
            ..Nested::default()
        };

        apply_update(&mut component, fields(), None, "list.0", Value::from(9)).expect("updates");

        assert_eq!(component.list, [9, 2]);
    }

    #[test]
    fn a_removal_deletes_the_entry() {
        let mut component = Nested {
            list: vec![1, 2, 3],
            ..Nested::default()
        };

        apply_update(&mut component, fields(), None, "list.1", Value::from("__rm__")).expect("updates");

        assert_eq!(component.list, [1, 3]);
    }

    #[test]
    fn a_dotted_update_creates_missing_objects() {
        let mut component = Nested::default();

        apply_update(
            &mut component,
            fields(),
            None,
            "config.theme.color",
            Value::from("dark"),
        )
        .expect("updates");

        assert_eq!(component.config["theme"]["color"], serde_json::json!("dark"));
    }

    #[test]
    fn an_unknown_root_is_reported() {
        let mut component = Nested::default();

        let error = apply_update(&mut component, fields(), None, "nope.deeper", Value::from(1)).expect_err("unknown");

        assert!(matches!(error, LivewireError::UnknownProperty { .. }));
    }

    #[test]
    fn a_locked_root_is_rejected_even_through_a_path() {
        let mut component = Nested::default();

        let error = apply_update(&mut component, fields(), None, "id.inner", Value::from(1)).expect_err("locked");

        assert!(matches!(error, LivewireError::LockedProperty { .. }));
    }

    #[test]
    fn a_path_deeper_than_the_limit_is_rejected() {
        let mut component = Nested::default();

        let error =
            apply_update(&mut component, fields(), Some(2), "config.a.b.c", Value::from(1)).expect_err("too deep");

        assert!(matches!(error, LivewireError::NestingDepthExceeded { max: 2, .. }));
    }

    #[test]
    fn a_slot_fragment_names_the_component_that_holds_it() {
        let fragment = slot_fragment("abc", "header", "<h1>hi</h1>");

        assert_eq!(
            fragment,
            "<!--[if FRAGMENT:type=slot|name=header|token=header|id=abc]><![endif]--><h1>hi</h1>\
             <!--[if ENDFRAGMENT:type=slot|name=header|token=header|id=abc]><![endif]-->"
        );
        assert!(
            fragment_of(&fragment, "slot", "header").is_some(),
            "the parser reads it back"
        );
    }

    #[test]
    fn slots_leave_the_mount_params() {
        let params = Params::Named(Map::from_iter([
            ("step".to_owned(), Value::from(1)),
            ("slot".to_owned(), Value::from("<em>x</em>")),
            ("slots".to_owned(), Value::from("named")),
        ]));

        let (params, slots) = take_slots(params);

        let Params::Named(params) = params else {
            panic!("named params")
        };
        assert_eq!(params.get("step"), Some(&Value::from(1)), "a real param stays");
        assert!(params.get("slot").is_none(), "the slot is not a mount param");
        assert!(params.get("slots").is_none());
        assert_eq!(slots.get("slot"), Some(&Value::from("<em>x</em>")));
        assert_eq!(slots.get("slots"), Some(&Value::from("named")));
    }

    #[test]
    fn positional_params_carry_no_slots() {
        let (params, slots) = take_slots(Params::List(vec![Value::from(1)]));

        assert!(matches!(params, Params::List(_)));
        assert!(slots.is_empty());
    }

    #[test]
    fn a_fragment_is_cut_out_by_its_own_markers() {
        let open = |name: &str, token: &str| {
            format!("<!--[if FRAGMENT:type=island|name={name}|token={token}|mode=morph]><![endif]-->")
        };
        let close = |name: &str, token: &str| {
            format!("<!--[if ENDFRAGMENT:type=island|name={name}|token={token}|mode=morph]><![endif]-->")
        };
        let html = [
            "a",
            &open("outer", "t1"),
            &open("inner", "t2"),
            "i",
            &close("inner", "t2"),
            "x",
            &close("outer", "t1"),
            "b",
        ]
        .concat();

        let inner = fragment_of(&html, "island", "inner").expect("the inner island");
        assert!(inner.starts_with("<!--[if FRAGMENT:type=island|name=inner"));
        assert!(
            !inner.contains("name=outer"),
            "the inner island ends at its own closer: {inner}"
        );

        let outer = fragment_of(&html, "island", "outer").expect("the outer island");
        assert!(
            outer.contains("name=inner"),
            "the outer island spans the inner one: {outer}"
        );
        assert!(outer.ends_with("mode=morph]><![endif]-->"));

        assert!(fragment_of(&html, "island", "missing").is_none());
        assert!(fragment_of(&html, "slot", "outer").is_none(), "the kind must match too");
    }

    #[test]
    fn a_fragment_reaches_append_and_prepend_with_their_mode() {
        let html = "<!--[if FRAGMENT:type=island|name=log|token=t1|mode=morph]><![endif]-->row<!--[if ENDFRAGMENT:type=island|name=log|token=t1|mode=morph]><![endif]-->";

        let appended = fragment_in_mode(fragment_of(html, "island", "log").expect("the island"), "append");

        assert_eq!(
            appended.matches("mode=append").count(),
            2,
            "both markers name the mode: {appended}"
        );
        assert!(
            !appended.contains("mode=morph"),
            "no marker keeps the old mode: {appended}"
        );
        assert!(appended.contains(">row<"), "the content is untouched: {appended}");

        assert_eq!(
            fragment_in_mode(html.to_owned(), "morph"),
            html,
            "morph leaves the fragment alone"
        );
    }

    #[test]
    fn the_depth_limit_counts_the_root() {
        let mut component = Nested::default();

        apply_update(&mut component, fields(), Some(2), "config.a", Value::from(1)).expect("within the limit");
    }

    #[test]
    fn a_mount_separates_props_from_forwarded_attributes() {
        let attributes = Map::from_iter([("class".to_owned(), Value::from("p-4"))]);
        let params = Params::Named(Map::from_iter([
            ("title".to_owned(), Value::from("hello")),
            ("name".to_owned(), Value::from("sergio")),
            ("lazy".to_owned(), Value::from(true)),
            ("@click".to_owned(), Value::from("open()")),
        ]));

        let (props, forwarded) = separate(params, fields(), attributes);

        let Params::Named(props) = props else {
            panic!("named props")
        };
        assert_eq!(props["title"], serde_json::json!("hello"));
        assert_eq!(props["lazy"], serde_json::json!(true));
        assert!(!props.contains_key("name"));
        assert_eq!(forwarded["class"], serde_json::json!("p-4"));
        assert_eq!(forwarded["name"], serde_json::json!("sergio"));
        // A reserved param stays with the component instead of becoming an attribute, as upstream's
        // `isReservedParam` does.
        assert!(!forwarded.contains_key("@click"));
    }

    #[test]
    fn a_positional_mount_keeps_its_parameters() {
        let (props, forwarded) = separate(Params::List(vec![Value::from(1)]), fields(), Map::new());

        assert!(matches!(props, Params::List(_)));
        assert!(forwarded.is_empty());
    }

    #[test]
    fn the_first_tag_name_is_read_from_the_markup() {
        assert_eq!(first_tag_name("<div class=\"a\">").as_deref(), Some("div"));
        assert_eq!(first_tag_name("  <my-widget>").as_deref(), Some("my-widget"));
        assert_eq!(first_tag_name("no markup"), None);
    }

    #[test]
    fn a_view_is_tried_under_its_directory_and_own_name() {
        let candidates = view_candidates("livewire.posts");

        assert_eq!(candidates[0], "livewire.posts");
        assert!(candidates.contains(&"livewire.⚡posts".to_owned()));
        assert!(candidates.contains(&"livewire.posts.index".to_owned()));
        assert!(candidates.contains(&"livewire.posts.⚡index".to_owned()));
        assert!(candidates.contains(&"livewire.posts.posts".to_owned()));
        assert!(candidates.contains(&"livewire.posts.⚡posts".to_owned()));
        assert!(candidates.contains(&"livewire.⚡posts.posts".to_owned()));
        assert!(candidates.contains(&"livewire.posts.⚡index.index".to_owned()));
        assert!(candidates.contains(&"livewire.posts.⚡posts.posts".to_owned()));
        assert!(candidates.contains(&"livewire.posts.index.index".to_owned()));
        assert!(candidates.contains(&"livewire.posts.posts.posts".to_owned()));

        let nested = view_candidates("livewire.articles.posts");
        assert!(nested.contains(&"livewire.articles.⚡posts.posts".to_owned()));
        assert!(nested.contains(&"livewire.articles.posts.⚡posts.posts".to_owned()));

        let namespaced = view_candidates("pkg::views.posts");
        assert!(namespaced.contains(&"pkg::views.posts.index".to_owned()));
        assert!(namespaced.contains(&"pkg::views.⚡posts.posts".to_owned()));

        // An explicit `index` view is used as written, without deriving an `.index.index` form.
        let explicit = view_candidates("livewire.posts.index");
        assert!(explicit.contains(&"livewire.posts.index".to_owned()));
        assert!(!explicit.iter().any(|name| name.ends_with(".index.index")));
    }
}
