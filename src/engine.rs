//! The `.livewire` template engine: MiniJinja over the component's compiled source.
//!
//! A component's view is `resources/views/livewire/{name}.livewire`, or a namespace's directory. The
//! engine compiles the component directives into Jinja first, injects the morph markers and derived
//! wire keys, then renders with the framework's helpers and Livewire's own functions, so a component
//! template behaves like an ordinary `.html` view that can also render child components.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::sync::{Arc, PoisonError, RwLock, Weak};

use laravel::view::minijinja::value::merge_maps;
use laravel::view::minijinja::{AutoEscape, Environment, Error, ErrorKind, UndefinedBehavior, Value};
use laravel::view::{DataLayers, Engine, Html, Template, TemplateError, ViewFinder};
use serde_json::Map;

use crate::assets::FrontendAssets;
use crate::compile::{CompileOptions, TemplateIdentity};
use crate::component::Params;
use crate::config::LivewireConfig;
use crate::context::LivewireRequest;
use crate::frontend::Endpoints;
use crate::registry::ComponentRegistry;

/// Renders `.livewire` component views.
pub struct LivewireEngine {
    registry: Arc<ComponentRegistry>,
    environments: RwLock<Vec<Cached>>,
}

struct Cached {
    finder: Weak<ViewFinder>,
    environment: Arc<Environment<'static>>,
}

impl LivewireEngine {
    /// Creates the engine for the application's registered components.
    #[must_use]
    pub fn new(registry: Arc<ComponentRegistry>) -> Self {
        Self {
            registry,
            environments: RwLock::default(),
        }
    }

    /// The registry the engine renders components from.
    #[must_use]
    pub fn registry(&self) -> &Arc<ComponentRegistry> {
        &self.registry
    }

    /// The environment for a finder, built once per finder unless the application debugs its views.
    fn environment(&self, finder: &Arc<ViewFinder>, debug: bool) -> Arc<Environment<'static>> {
        if !debug {
            let cached = self
                .environments
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .find(|cached| std::ptr::eq(cached.finder.as_ptr(), Arc::as_ptr(finder)))
                .map(|cached| Arc::clone(&cached.environment));

            if let Some(environment) = cached {
                return environment;
            }
        }

        // Build outside the lock: a template configurator may render a view of its own.
        let environment = Arc::new(build_environment(
            Arc::clone(&self.registry),
            Some(Arc::downgrade(finder)),
            debug,
        ));

        if !debug {
            let mut environments = self.environments.write().unwrap_or_else(PoisonError::into_inner);
            environments.retain(|cached| cached.finder.strong_count() > 0);
            environments.push(Cached {
                finder: Arc::downgrade(finder),
                environment: Arc::clone(&environment),
            });
        }

        environment
    }
}

impl Engine for LivewireEngine {
    fn render(&self, template: &Template<'_>) -> Result<Html, laravel::Error> {
        let source = template.source()?;
        let identity = TemplateIdentity {
            name: template.name().to_owned(),
            source: template.name().to_owned(),
        };

        let compiled = crate::compile::compile_with_islands(
            &source,
            &identity,
            compile_options(LivewireConfig::of(template.config())),
        );

        let environment = self.environment(template.finder(), template.debug());
        let layers = template.data_layers();

        let context = merge_maps([
            crate::jinja_helpers::session_context(template.session()),
            crate::jinja_helpers::old_input_context(template.old_input()),
            json_map(layers.shared),
            json_map(layers.request),
            json_map(layers.view),
            markup(layers),
        ]);

        let html =
            render_compiled(&environment, &compiled, &context).map_err(|error| template_error(&error, template))?;

        Ok(Html::raw(html))
    }
}

/// Renders a component's template, or the islands an update targets.
///
/// An island-only update renders each targeted island's extracted body with the same data and
/// wraps it in the fragment markers the browser matches by token; the component's own template is
/// not rendered.
fn render_compiled(
    environment: &Environment<'static>,
    compiled: &crate::compile::Compiled,
    context: &Value,
) -> Result<String, Error> {
    if let Some(error) = compiled.errors.first() {
        return Err(Error::new(ErrorKind::InvalidOperation, error.clone()));
    }

    let request = LivewireRequest::current();
    let rendering = request.as_ref().and_then(|request| request.rendering());
    let (targets, mount) = match (&request, &rendering) {
        (Some(request), Some(id)) => request
            .read(id, |state| (state.island_targets.clone(), state.island_mount))
            .unwrap_or_default(),
        _ => (Vec::new(), false),
    };

    let island_path = !targets.is_empty()
        && compiled
            .islands
            .iter()
            .any(|island| targets.iter().any(|target| target.name == island.name));

    let phase = if island_path {
        if mount {
            crate::context::IslandPhase::Mount
        } else {
            crate::context::IslandPhase::Island
        }
    } else {
        match (&request, &rendering) {
            (Some(request), Some(id)) => request
                .read(id, |state| state.island_phase)
                .unwrap_or(crate::context::IslandPhase::Mount),
            _ => crate::context::IslandPhase::Mount,
        }
    };

    if island_path && let (Some(request), Some(id)) = (&request, &rendering) {
        request.change(id, |state| {
            state.island_phase = phase;
            state.island_rendered = true;
        });
    }

    if let (Some(request), Some(id)) = (&request, &rendering) {
        let islands = island_list(compiled);
        request.change(id, |state| state.islands = islands);
    }

    // Every island body renders on its own, with the component's data and no template locals from
    // the component's own view. Each fragment is published as soon as it exists, because a later
    // (outer) body inserts its nested islands through `__lw_island_html` while it renders.
    if let (Some(request), Some(id)) = (&request, &rendering) {
        request.change(id, |state| state.island_html.clear());
    }

    for island in &compiled.islands {
        let html = match island_mode(phase, island) {
            IslandMode::Content => {
                let inner = island_body(environment, island, &serde_json::Map::new(), context)?;
                crate::compile::island_fragment(&island.name, &island.token, &island.mode, &inner)
            }
            IslandMode::Placeholder => island_placeholder(environment, island, context)?,
            IslandMode::Skip => crate::compile::island_fragment(&island.name, &island.token, "skip", ""),
        };

        if let (Some(request), Some(id)) = (&request, &rendering) {
            request.change(id, |state| {
                state
                    .island_html
                    .insert(island.token.clone(), serde_json::Value::String(html));
            });
        }
    }

    if island_path {
        let mut html = String::new();

        for target in &targets {
            for island in compiled.islands.iter().filter(|island| island.name == target.name) {
                let inner = island_body(environment, island, &target.with, context)?;

                html.push_str(&crate::compile::island_fragment(
                    &island.name,
                    &island.token,
                    &target.mode,
                    &inner,
                ));
            }
        }

        return Ok(html);
    }

    let prepared = preprocess_blocks(&compiled.template);
    let template = environment.template_from_str(&prepared)?;

    template.render(context)
}

/// What one island renders as in this pass.
enum IslandMode {
    /// Its body, rendered on its own.
    Content,
    /// Its placeholder, or an empty element that carries the load attribute.
    Placeholder,
    /// A marker pair with no content, which the browser leaves alone.
    Skip,
}

/// What `island` renders as in `phase`.
fn island_mode(phase: crate::context::IslandPhase, island: &crate::compile::Island) -> IslandMode {
    let loading = island.lazy || island.defer || island.skip;

    match phase {
        crate::context::IslandPhase::Mount if loading => IslandMode::Placeholder,
        crate::context::IslandPhase::Mount => IslandMode::Content,
        crate::context::IslandPhase::Update | crate::context::IslandPhase::Island if island.always => {
            IslandMode::Content
        }
        crate::context::IslandPhase::Update | crate::context::IslandPhase::Island => IslandMode::Skip,
    }
}

/// The islands a compiled template declares, in source order as `(name, token)`.
fn island_list(compiled: &crate::compile::Compiled) -> Vec<(String, String)> {
    let mut islands: Vec<&crate::compile::Island> = compiled.islands.iter().collect();
    islands.sort_by_key(|island| {
        island
            .token
            .rsplit_once('-')
            .and_then(|(_, occurrence)| occurrence.parse::<usize>().ok())
            .unwrap_or(usize::MAX)
    });

    islands
        .into_iter()
        .map(|island| (island.name.clone(), island.token.clone()))
        .collect()
}

thread_local! {
    /// One frame per placeholder render in progress; true once its `@endplaceholder` ran.
    static PLACEHOLDER_FRAMES: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

fn placeholder_push() {
    PLACEHOLDER_FRAMES.with(|frames| frames.borrow_mut().push(false));
}

fn placeholder_pop() {
    PLACEHOLDER_FRAMES.with(|frames| {
        frames.borrow_mut().pop();
    });
}

fn placeholder_done() -> bool {
    PLACEHOLDER_FRAMES.with(|frames| frames.borrow().last().copied().unwrap_or(false))
}

fn placeholder_stop() {
    PLACEHOLDER_FRAMES.with(|frames| {
        if let Some(done) = frames.borrow_mut().last_mut() {
            *done = true;
        }
    });
}

/// Renders one island's body, with the directive's `with` values and the call's over them.
fn island_body(
    environment: &Environment<'static>,
    island: &crate::compile::Island,
    with: &serde_json::Map<String, serde_json::Value>,
    context: &Value,
) -> Result<String, Error> {
    render_island_source(environment, island, &island.source, with, context)
}

/// Renders an island template with the directive's `with` locals and the call's overrides.
fn render_island_source(
    environment: &Environment<'static>,
    island: &crate::compile::Island,
    source_text: &str,
    with: &serde_json::Map<String, serde_json::Value>,
    context: &Value,
) -> Result<String, Error> {
    let mut source = String::new();

    for (key, value) in &island.with {
        let _ = write!(source, "{{% set {key} = {value} %}}");
    }

    for (key, value) in with {
        if !is_identifier(key) {
            return Err(Error::new(
                ErrorKind::InvalidOperation,
                format!("island `with` key `{key}` is not a variable name"),
            ));
        }

        let _ = write!(source, "{{% set {key} = {} %}}", jinja_literal(value));
    }

    source.push_str(source_text);

    let prepared = preprocess_blocks(&source);
    let template = environment.template_from_str(&prepared)?;

    template.render(context)
}

/// The placeholder fragment for a lazy, deferred, or skipped island.
fn island_placeholder(
    environment: &Environment<'static>,
    island: &crate::compile::Island,
    context: &Value,
) -> Result<String, Error> {
    let mut html = match &island.placeholder {
        Some(source) => {
            placeholder_push();
            let rendered = render_island_source(environment, island, source, &serde_json::Map::new(), context);
            placeholder_pop();
            rendered?
        }
        None => String::new(),
    };

    let attribute = if island.lazy {
        Some("wire:intersect.once=\"__lazyLoadIsland\"")
    } else if island.defer {
        Some("wire:init=\"__lazyLoadIsland\"")
    } else {
        None
    };

    if let Some(attribute) = attribute {
        html = crate::compile::inject_island_attribute(&html, attribute);
    }

    Ok(crate::compile::island_fragment(
        &island.name,
        &island.token,
        "morph",
        &html,
    ))
}

/// Renders a component view written in the component module, which has no finder.
///
/// # Errors
///
/// Fails when the source does not compile, or fails to render.
pub fn render_inline(
    registry: &Arc<ComponentRegistry>,
    source: &'static str,
    data: &Map<String, serde_json::Value>,
) -> Result<String, crate::error::LivewireError> {
    render_inline_with(registry, source, data, &Map::new())
}

/// Renders an inline view with `markup` marked safe, so a slot's elements are not escaped.
pub fn render_inline_with(
    registry: &Arc<ComponentRegistry>,
    source: &'static str,
    data: &Map<String, serde_json::Value>,
    markup: &Map<String, serde_json::Value>,
) -> Result<String, crate::error::LivewireError> {
    let identity = TemplateIdentity {
        name: "inline".to_owned(),
        source: format!("inline:{}", crate::compile::hash_text(source)),
    };

    let compiled = crate::compile::compile_with_islands(source, &identity, compile_options(registry.config()));
    let environment = build_environment(Arc::clone(registry), None, false);

    let safe: Value = markup
        .iter()
        .map(|(name, html)| {
            (
                name.as_str(),
                Value::from_safe_string(html.as_str().unwrap_or_default().to_owned()),
            )
        })
        .collect();

    let context = merge_maps([
        crate::jinja_helpers::session_context(crate::session::current().as_ref()),
        crate::jinja_helpers::old_input_context(None),
        json_map(data),
        safe,
    ]);

    render_compiled(&environment, &compiled, &context).map_err(|error| crate::error::LivewireError::ViewNotFound {
        view: format!("inline: {error}"),
    })
}

/// The engine's compile options, from the application's configuration.
fn compile_options(config: &LivewireConfig) -> CompileOptions {
    CompileOptions {
        inject_morph_markers: config.inject_morph_markers,
        smart_wire_keys: config.smart_wire_keys,
    }
}

/// Builds the environment a `.livewire` template renders in.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the environment takes ownership of the registry's functions and of one clone of it"
)]
fn build_environment(
    registry: Arc<ComponentRegistry>,
    finder: Option<Weak<ViewFinder>>,
    debug: bool,
) -> Environment<'static> {
    let mut environment = Environment::new();
    environment.set_debug(debug);
    environment.set_auto_escape_callback(|_| AutoEscape::Html);
    environment.set_formatter(crate::jinja_helpers::format);
    environment.set_undefined_behavior(UndefinedBehavior::SemiStrict);

    // A compiled island is a placeholder call: the engine rendered its body separately, with the
    // component's data, and the template inserts that fragment here.
    environment.add_function("__lw_placeholder_done", placeholder_done);
    environment.add_function("__lw_placeholder_stop", || {
        placeholder_stop();
        ""
    });

    environment.add_function("__lw_island_html", |token: &str| -> Value {
        let html = LivewireRequest::current()
            .and_then(|request| {
                request.rendering().and_then(|id| {
                    request
                        .read(&id, |state| {
                            state
                                .island_html
                                .get(token)
                                .and_then(serde_json::Value::as_str)
                                .map(str::to_owned)
                        })
                        .flatten()
                })
            })
            .unwrap_or_default();

        Value::from_safe_string(html)
    });

    let locations: Vec<String> = (0..registry.config().component_locations.len())
        .map(crate::config::component_location_namespace)
        .collect();

    if let Some(finder) = finder {
        environment.set_loader(move |name| load(&finder, &locations, name));
    }

    crate::jinja_helpers::register(&mut environment);

    for configure in registry.template_configurators() {
        configure(&mut environment);
    }

    register_functions(&mut environment, &registry);

    environment
}

/// Adds Livewire's own template functions, which a component view and an ordinary page both use.
///
/// A `.html` page renders components with `{{ livewire("counter", {"count": 1}) }}` and puts the
/// runtime on the page with `{{ livewire_styles() }}` and `{{ livewire_scripts() }}`.
pub fn register_functions(environment: &mut Environment<'static>, registry: &Arc<ComponentRegistry>) {
    let components = Arc::clone(registry);
    environment.add_function("livewire", move |name: &str, params: Value, key: Option<Value>| {
        let params = match params.kind() {
            laravel::view::minijinja::value::ValueKind::Undefined
            | laravel::view::minijinja::value::ValueKind::None => Params::List(Vec::new()),
            _ => {
                let json = serde_json::to_value(&params)
                    .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
                Params::from_json(json).map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?
            }
        };

        let key = key.and_then(|key| key.as_str().map(str::to_owned));

        crate::render::mount_child(&components, name, params, key, Map::new())
            .map(Value::from_safe_string)
            .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))
    });

    // A `@script` block is captured, not printed: the browser runs it from `effects.scripts`, once
    // per component instance. An `@assets` block is captured into the response-level assets, once
    // per page.
    environment.add_function("livewire_script_block", |token: &str, html: &str| -> String {
        let Some(request) = LivewireRequest::current() else {
            return String::new();
        };
        let Some(id) = request.rendering() else {
            return String::new();
        };

        let name = request.read(&id, |state| state.name.clone()).unwrap_or_default();
        let key = format!("{name}:{token}");
        let html = html.to_owned();

        request.change(&id, |state| {
            if !state.scripts.iter().any(|(existing, _)| existing == &key) {
                state.scripts.push((key.clone(), html.clone()));
            }
        });

        String::new()
    });

    environment.add_function("livewire_asset_block", |token: &str, html: &str| -> String {
        let Some(request) = LivewireRequest::current() else {
            return String::new();
        };
        let Some(id) = request.rendering() else {
            return String::new();
        };

        let name = request.read(&id, |state| state.name.clone()).unwrap_or_default();
        let key = format!("{name}:{token}");
        let html = html.to_owned();

        // A key the snapshot already carries has run on the page: keep it in the memo, but do not
        // send its markup again.
        let seen = request
            .read(&id, |state| state.seen_assets.iter().any(|seen| seen == &key))
            .unwrap_or(false);

        if !seen && request.add_asset(&key, &html) {
            request.change(&id, |state| {
                state.assets.push((key.clone(), html.clone()));
            });
        }

        String::new()
    });

    let styles = registry.config().clone();
    environment.add_function("livewire_styles", move || {
        if let Some(request) = LivewireRequest::current() {
            request.mark_styles_rendered();
        }

        Value::from_safe_string(FrontendAssets::new(&styles, endpoints(&styles)).styles().into_string())
    });

    let scripts = registry.config().clone();
    environment.add_function("livewire_scripts", move || {
        if let Some(request) = LivewireRequest::current() {
            request.mark_scripts_rendered();
        }

        let csrf = crate::session::csrf_token().unwrap_or_default();
        let nonce = laravel::view::csp_nonce();

        Value::from_safe_string(
            FrontendAssets::new(&scripts, endpoints(&scripts))
                .scripts(&csrf, nonce.as_deref(), &[])
                .into_string(),
        )
    });

    environment.add_function("livewire_preview_url", |filename: &str| -> Value {
        crate::uploads::preview_url(filename)
            .map(Value::from_safe_string)
            .unwrap_or_default()
    });

    let config = registry.config().clone();
    environment.add_function("livewire_script_config", move || {
        let csrf = crate::session::csrf_token().unwrap_or_default();
        let nonce = laravel::view::csp_nonce();

        Value::from_safe_string(FrontendAssets::new(&config, endpoints(&config)).script_config(&csrf, nonce.as_deref()))
    });
}

/// The endpoint paths of the application being rendered.
fn endpoints(config: &LivewireConfig) -> Endpoints {
    let _ = config;

    match app_key() {
        Some(key) => Endpoints::new(&key),
        None => Endpoints::new("livewire"),
    }
}

/// The application's key as the configuration spells it, which the endpoint prefix hashes.
///
/// It must be the same string the provider hashed, so the page's update URI and the registered
/// route agree.
pub(crate) fn app_key() -> Option<String> {
    use laravel_core::context::Internals as _;

    let context = laravel_core::context::Context::current()?;

    context.config().app.key.clone()
}

/// Loads a view a component template extends or includes, from the application's views.
fn load(finder: &Weak<ViewFinder>, locations: &[String], name: &str) -> Result<Option<String>, Error> {
    let finder = finder
        .upgrade()
        .ok_or_else(|| Error::new(ErrorKind::InvalidOperation, "the application's views are gone"))?;

    let file = finder
        .find_with(name, &["livewire", "html"])
        .or_else(|error| {
            if name.contains("::") {
                return Err(error);
            }

            locations
                .iter()
                .find_map(|namespace| {
                    finder
                        .find_with(&format!("{namespace}::{name}"), &["livewire", "html"])
                        .ok()
                })
                .ok_or(error)
        })
        .map_err(|error| Error::new(ErrorKind::TemplateNotFound, error.to_string()))?;

    file.contents()
        .map(|source| Some(source.into_owned()))
        .map_err(|error| {
            Error::new(
                ErrorKind::InvalidOperation,
                format!("the view `{name}` can't be read from {}", file.path.display()),
            )
            .with_source(error)
        })
}

/// Whether `key` is a plain variable name, which a `{% set %}` can bind.
fn is_identifier(key: &str) -> bool {
    let mut characters = key.chars();

    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters.all(|character| character.is_alphanumeric() || character == '_')
}

/// A JSON value as a Jinja literal, so a runtime `with` value can become a template local.
fn jinja_literal(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "none".to_owned(),
        serde_json::Value::Bool(value) => value.to_string(),
        serde_json::Value::Number(value) => value.to_string(),
        serde_json::Value::String(value) => serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned()),
        serde_json::Value::Array(values) => {
            format!("[{}]", values.iter().map(jinja_literal).collect::<Vec<_>>().join(", "))
        }
        serde_json::Value::Object(map) => format!(
            "{{{}}}",
            map.iter()
                .map(|(key, value)| format!(
                    "{}: {}",
                    serde_json::to_string(key).unwrap_or_default(),
                    jinja_literal(value)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Rewrites the asset and script blocks into conditionals that render once per request, which
/// MiniJinja can express without a compiler extension.
fn preprocess_blocks(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    let mut assets = 0usize;
    let mut scripts = 0usize;
    let mut asset_blocks: Vec<usize> = Vec::new();
    let mut script_blocks: Vec<usize> = Vec::new();

    while let Some(start) = rest.find("{%") {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];

        if let Some(length) = directive(tail, "livewire_assets") {
            asset_blocks.push(assets);
            let _ = write!(out, "{{% set lw_assets_{assets} %}}");
            assets += 1;
            rest = &tail[length..];
        } else if let Some(length) = directive(tail, "endlivewire_assets") {
            let block = asset_blocks.pop().unwrap_or(0);
            let _ = write!(
                out,
                "{{% endset %}}{{{{ livewire_asset_block(\"assets:{block}\", lw_assets_{block}) }}}}"
            );
            rest = &tail[length..];
        } else if let Some(length) = directive(tail, "livewire_script") {
            script_blocks.push(scripts);
            let _ = write!(out, "{{% set lw_script_{scripts} %}}");
            scripts += 1;
            rest = &tail[length..];
        } else if let Some(length) = directive(tail, "endlivewire_script") {
            let block = script_blocks.pop().unwrap_or(0);
            let _ = write!(
                out,
                "{{% endset %}}{{{{ livewire_script_block(\"script:{block}\", lw_script_{block}) }}}}"
            );
            rest = &tail[length..];
        } else {
            out.push_str("{%");
            rest = &tail[2..];
        }
    }

    out.push_str(rest);
    out
}

/// The length of `{% name %}` when `tail` starts with it.
fn directive(tail: &str, name: &str) -> Option<usize> {
    let rest = tail.strip_prefix("{%")?;
    let rest = rest.trim_start().strip_prefix(name)?;
    let rest = rest.trim_start().strip_prefix("%}")?;

    Some(tail.len() - rest.len())
}

/// The markup a view was given, which renders unescaped.
fn markup(layers: DataLayers<'_>) -> Value {
    layers
        .markup
        .iter()
        .map(|(name, markup)| (name.as_str(), Value::from_safe_string(markup.as_str().to_owned())))
        .collect()
}

/// A JSON map as a template value.
fn json_map(map: &Map<String, serde_json::Value>) -> Value {
    map.iter()
        .map(|(name, value)| (name.clone(), crate::jinja_helpers::json_value(value)))
        .collect()
}

/// A template error at its file and line, as the framework reports it.
fn template_error(error: &Error, template: &Template<'_>) -> laravel::Error {
    let mut located = TemplateError::new(error.kind().to_string(), template.path());

    if let Some(line) = error.line() {
        located = located.line(line);
    }
    if let Ok(contents) = template.source() {
        located = located.contents(contents);
    }

    located.into()
}

impl std::fmt::Debug for LivewireEngine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LivewireEngine")
            .field("components", &self.registry.names().len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::{directive, island_list, preprocess_blocks};

    #[test]
    fn islands_are_listed_in_source_order() {
        let compiled = crate::compile::compile_with_islands(
            "@island(name: 'outer')@island(name: 'inner')x@endisland@endisland@island(name: 'after')y@endisland",
            &crate::compile::TemplateIdentity {
                name: "inline".to_owned(),
                source: "inline".to_owned(),
            },
            crate::compile::CompileOptions {
                inject_morph_markers: false,
                smart_wire_keys: false,
            },
        );

        let names: Vec<String> = island_list(&compiled).into_iter().map(|(name, _token)| name).collect();

        assert_eq!(names, ["outer", "inner", "after"]);
    }

    #[test]
    fn a_script_block_is_captured_and_numbered_from_zero() {
        let source = "<div>{% livewire_script %}window.run = 1;{% endlivewire_script %}{% livewire_script %}two{% endlivewire_script %}</div>";

        let out = preprocess_blocks(source);

        assert_eq!(
            out,
            "<div>{% set lw_script_0 %}window.run = 1;{% endset %}{{ livewire_script_block(\"script:0\", lw_script_0) }}\
             {% set lw_script_1 %}two{% endset %}{{ livewire_script_block(\"script:1\", lw_script_1) }}</div>"
        );
        assert!(!out.contains("{% livewire_script %}"), "no block marker is left: {out}");
    }

    #[test]
    fn assets_and_scripts_are_numbered_apart() {
        let source = "{% livewire_assets %}a{% endlivewire_assets %}{% livewire_script %}s{% endlivewire_script %}";

        let out = preprocess_blocks(source);

        assert_eq!(
            out,
            "{% set lw_assets_0 %}a{% endset %}{{ livewire_asset_block(\"assets:0\", lw_assets_0) }}\
             {% set lw_script_0 %}s{% endset %}{{ livewire_script_block(\"script:0\", lw_script_0) }}"
        );
    }

    #[test]
    fn anything_else_is_left_exactly_as_it_was() {
        for source in [
            "",
            "plain text",
            "{% if count > 0 %}yes{% endif %}",
            "{% for item in items %}{{ item }}{% endfor %}",
            "<p>{ not jinja }</p>",
        ] {
            assert_eq!(preprocess_blocks(source), source, "{source:?} is untouched");
        }
    }

    #[test]
    fn a_directive_needs_its_own_word_and_a_close() {
        // Whitespace inside the tags is allowed, as Jinja allows it.
        assert!(directive("{%   livewire_script   %}body", "livewire_script").is_some());
        assert!(directive("{%livewire_script%}", "livewire_script").is_some());

        // A longer word is another directive, and a missing close is not a block at all.
        assert!(directive("{% livewire_scripture %}", "livewire_script").is_none());
        assert!(directive("{% livewire_script ", "livewire_script").is_none());
        assert!(directive("{{ livewire_script }}", "livewire_script").is_none());
    }

    #[test]
    fn a_directive_reports_its_whole_length() {
        let tail = "{% livewire_assets %}rest";
        let length = directive(tail, "livewire_assets").expect("the directive");

        assert_eq!(&tail[length..], "rest", "the caller continues after the tag");
    }
}
