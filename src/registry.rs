//! The components, synthesizers, and template hooks an application registers once, frozen into one
//! shared value before the application boots.
//!
//! Component definitions live in the application, never in a global: the registry is built from the
//! application's provider, shared through the container, and handed to the engine and the update
//! handler. Two applications in one test process therefore keep their own components.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use laravel::view::minijinja::Environment;

use crate::component::{Component, WireField};
use crate::config::LivewireConfig;
use crate::synthesizers::Synth;

/// Why an application's component registration was rejected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    /// Two components were registered under one name.
    #[error("two components are registered as [{name}]: a component name must be unique")]
    DuplicateComponent {
        /// The name both components claimed.
        name: String,
    },
    /// Two synthesizers were registered under one key.
    #[error("two synthesizers are registered with the key [{key}]: a synthesizer key must be unique")]
    DuplicateSynth {
        /// The key both synthesizers claimed.
        key: String,
    },
    /// A component name is empty, or carries characters a name cannot.
    #[error("the component name [{name}] is not valid: use letters, digits, dashes, dots, slashes, or `::`")]
    InvalidName {
        /// The rejected name.
        name: String,
    },
}

/// The definition of one registered component.
struct Registration {
    /// Builds a default instance, which the server then hydrates or mounts.
    factory: Box<dyn Fn() -> Box<dyn Component> + Send + Sync>,
    /// The component's wire-public fields, which the derive monomorphized for its type.
    fields: fn() -> &'static [WireField],
    /// The Rust type, for diagnostics.
    type_name: &'static str,
}

impl fmt::Debug for Registration {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Registration")
            .field("type_name", &self.type_name)
            .finish_non_exhaustive()
    }
}

/// A callback that configures the `.livewire` engine's environment.
pub type TemplateConfigurator = Arc<dyn Fn(&mut Environment<'static>) + Send + Sync>;

/// The components and template hooks one application registered.
pub struct ComponentRegistry {
    components: BTreeMap<String, Registration>,
    synthesizers: BTreeSet<&'static str>,
    templates: Vec<TemplateConfigurator>,
    config: LivewireConfig,
    synthesize_placeholder: bool,
    hooks: crate::hooks::Hooks,
    persistent: Vec<std::sync::Arc<dyn crate::persistent::PersistentMiddleware>>,
    gates: BTreeMap<String, crate::gates::Gate>,
}

impl fmt::Debug for ComponentRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ComponentRegistry")
            .field("components", &self.components)
            .field("synthesizers", &self.synthesizers)
            .field("templates", &self.templates.len())
            .field("config", &self.config)
            .field("hooks", &self.hooks)
            .field("persistent", &self.persistent.len())
            .field("gates", &self.gates.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl ComponentRegistry {
    /// An empty registry for an application configured with `config`.
    #[must_use]
    pub fn new(config: LivewireConfig) -> Self {
        let mut registry = Self {
            components: BTreeMap::new(),
            synthesizers: BTreeSet::new(),
            templates: Vec::new(),
            config,
            synthesize_placeholder: true,
            hooks: crate::hooks::Hooks::default(),
            persistent: Vec::new(),
            gates: BTreeMap::new(),
        };

        // The adapters every application has, whether or not it registers its own.
        registry.synthesizers.insert(crate::synthesizers::Arr::KEY);
        registry.synthesizers.insert(crate::synthesizers::Std::KEY);
        registry.synthesizers.insert(crate::synthesizers::Str::KEY);
        registry.synthesizers.insert(crate::synthesizers::Int::KEY);
        registry.synthesizers.insert(crate::synthesizers::Float::KEY);

        registry
    }

    /// Registers an authorization gate: a named check any action can reuse with
    /// `#[livewire(authorize(gate("name")))]`.
    ///
    /// The check receives the update's HTTP request, so it can read the signed-in user, a route
    /// parameter, or a header. Registering the same name twice replaces the earlier check.
    pub fn gate<F, Fut>(&mut self, name: impl Into<String>, check: F) -> &mut Self
    where
        F: Fn(Option<std::sync::Arc<laravel::http::Request>>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = bool> + Send + 'static,
    {
        self.gates.insert(name.into(), crate::gates::Gate::new(check));

        self
    }

    /// The gate registered under `name`.
    #[must_use]
    pub fn gate_check(&self, name: &str) -> Option<&crate::gates::Gate> {
        self.gates.get(name)
    }

    /// Registers a guard that runs on every update of a component mounted by a page.
    ///
    /// The guard sees the update's request and the page the component was mounted from, so a route
    /// guard the page ran runs again when the browser drives the component.
    pub fn persistent(&mut self, guard: impl crate::persistent::PersistentMiddleware + 'static) -> &mut Self {
        self.persistent.push(std::sync::Arc::new(guard));

        self
    }

    /// The guards an update runs, in registration order.
    pub(crate) fn persistent_guards(&self) -> &[std::sync::Arc<dyn crate::persistent::PersistentMiddleware>] {
        &self.persistent
    }

    /// Registers a lifecycle hook, which the pipeline runs at each step.
    ///
    /// Hooks run in registration order, on every request, for every component.
    pub fn hook(&mut self, callback: impl Fn(&crate::hooks::HookEvent<'_>) + Send + Sync + 'static) -> &mut Self {
        self.hooks.push(std::sync::Arc::new(callback));

        self
    }

    /// Runs the registered hooks with `event`.
    pub(crate) fn run_hooks(&self, event: &crate::hooks::HookEvent<'_>) {
        self.hooks.run(event);
    }

    /// Registers a component under `name`.
    ///
    /// # Errors
    ///
    /// Fails when the name is invalid, or when another component already has it.
    pub fn register<C: Component + Default>(&mut self, name: impl Into<String>) -> Result<&mut Self, RegistryError> {
        let name = normalize_name(&name.into())?;

        self.insert(
            name,
            Registration {
                factory: Box::new(|| Box::new(C::default()) as Box<dyn Component>),
                fields: C::wire_fields,
                type_name: std::any::type_name::<C>(),
            },
        )?;

        Ok(self)
    }

    /// Registers a component that is built by `factory` rather than by `Default`.
    ///
    /// # Errors
    ///
    /// Fails when the name is invalid, or when another component already has it.
    pub fn register_with<C: Component + Default>(
        &mut self,
        name: impl Into<String>,
        factory: impl Fn() -> C + Send + Sync + 'static,
    ) -> Result<&mut Self, RegistryError> {
        let name = normalize_name(&name.into())?;

        self.insert(
            name,
            Registration {
                factory: Box::new(move || Box::new(factory()) as Box<dyn Component>),
                fields: C::wire_fields,
                type_name: std::any::type_name::<C>(),
            },
        )?;

        Ok(self)
    }

    fn insert(&mut self, name: String, registration: Registration) -> Result<(), RegistryError> {
        if self.components.contains_key(&name) {
            return Err(RegistryError::DuplicateComponent { name });
        }

        self.components.insert(name, registration);

        Ok(())
    }

    /// Registers a synthesizer, so that a snapshot may name its key.
    ///
    /// # Errors
    ///
    /// Fails when another synthesizer already has the key.
    pub fn register_synth<S: Synth>(&mut self) -> Result<&mut Self, RegistryError> {
        self.register_synth_key(S::KEY)
    }

    /// Registers a synthesizer key that a field already names.
    ///
    /// # Errors
    ///
    /// Fails when another synthesizer already has the key.
    pub fn register_synth_key(&mut self, key: &'static str) -> Result<&mut Self, RegistryError> {
        if !self.synthesizers.insert(key) {
            return Err(RegistryError::DuplicateSynth { key: key.to_owned() });
        }

        Ok(self)
    }

    /// Adds a callback that configures the `.livewire` engine, such as filters of the application's
    /// own.
    pub fn templates(&mut self, configure: impl Fn(&mut Environment<'static>) + Send + Sync + 'static) -> &mut Self {
        self.templates.push(Arc::new(configure));
        self
    }

    /// Whether a snapshot may name `key` as a synthesizer.
    #[must_use]
    pub fn has_synth(&self, key: &str) -> bool {
        self.synthesizers.contains(key)
    }

    /// The synthesizer keys the application registered.
    pub fn synth_keys(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.synthesizers.iter().copied()
    }

    /// A new instance of the component registered as `name`.
    #[must_use]
    pub fn instantiate(&self, name: &str) -> Option<Box<dyn Component>> {
        self.components.get(name).map(|registration| (registration.factory)())
    }

    /// The wire-public fields of the component registered as `name`.
    #[must_use]
    pub fn wire_fields(&self, name: &str) -> Option<&'static [WireField]> {
        self.components.get(name).map(|registration| (registration.fields)())
    }

    /// The names of the registered components, in order.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.components.keys().map(String::as_str)
    }

    /// Whether a component is registered.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.components.contains_key(name)
    }

    /// The callbacks that configure the engine.
    #[must_use]
    pub fn template_configurators(&self) -> &[TemplateConfigurator] {
        &self.templates
    }

    /// The configuration the application froze the registry with.
    #[must_use]
    pub fn config(&self) -> &LivewireConfig {
        &self.config
    }

    /// Whether the built-in placeholder renders a lazy component before it loads.
    #[must_use]
    pub fn synthesize_placeholder(&self) -> bool {
        self.synthesize_placeholder
    }

    /// Turns the built-in lazy placeholder off, for an application that renders its own.
    pub fn without_placeholder(&mut self) -> &mut Self {
        self.synthesize_placeholder = false;
        self
    }
}

/// Normalizes a component name: `/` becomes `.`, a leading `⚡` is removed, and `::` namespaces are
/// kept.
///
/// # Errors
///
/// Fails when the name is empty, or when it holds a character a name cannot, which keeps a crafted
/// name from escaping the registry or a view path.
pub fn normalize_name(name: &str) -> Result<String, RegistryError> {
    let name = without_emoji(name.trim());
    let name = name.trim_start_matches('/').replace('/', ".");

    let invalid = name.is_empty()
        || !name
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '-' | '_' | '.' | ':'))
        || name.contains("..")
        || name.starts_with('.')
        || name.ends_with('.');

    if invalid {
        return Err(RegistryError::InvalidName { name });
    }

    Ok(name)
}

/// Removes every `⚡` and the variation selector that may follow it, as upstream does.
///
/// A component name never carries the counting emoji: the name `⚡counter` and the file
/// `⚡counter.livewire` both address the component `counter`.
#[must_use]
pub fn without_emoji(name: &str) -> String {
    let mut stripped = String::with_capacity(name.len());
    let mut characters = name.chars().peekable();
    while let Some(character) = characters.next() {
        if character == '⚡' {
            if matches!(characters.peek(), Some('\u{FE0E}' | '\u{FE0F}')) {
                characters.next();
            }
        } else {
            stripped.push(character);
        }
    }
    stripped
}

/// The view name with `⚡` before its last segment, or `None` when it already carries one.
///
/// `livewire.counter` becomes `livewire.⚡counter`, and `pkg::views.counter` becomes
/// `pkg::views.⚡counter`: only the file stem takes the emoji, as upstream writes it.
#[must_use]
pub fn emoji_view_name(name: &str) -> Option<String> {
    let start = name
        .rfind('.')
        .map_or_else(|| name.rfind("::").map_or(0, |index| index + 2), |index| index + 1);
    let (prefix, leaf) = name.split_at(start);

    if leaf.is_empty() || leaf.starts_with('⚡') {
        return None;
    }

    Some(format!("{prefix}⚡{leaf}"))
}

/// The other spelling of `name`: `livewire.counter` and `livewire.⚡counter` name one view.
#[must_use]
pub fn emoji_variant(name: &str) -> Option<String> {
    if name.contains('⚡') {
        let stripped = without_emoji(name);
        (stripped != name).then_some(stripped)
    } else {
        emoji_view_name(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::ComponentContext;
    use crate::{LivewireComponent, component};

    #[derive(Default, LivewireComponent)]
    #[livewire(inline = "<div></div>")]
    struct Counter {
        count: i32,
    }

    #[component]
    impl Counter {
        pub fn increment(&mut self) {
            self.count += 1;
        }
    }

    #[derive(Default, LivewireComponent)]
    #[livewire(inline = "<div></div>")]
    struct Other {
        count: i32,
    }

    #[component]
    impl Other {}

    #[test]
    fn a_registered_component_can_be_instantiated_and_updated() {
        let mut registry = ComponentRegistry::new(LivewireConfig::default());
        registry.register::<Counter>("counter").expect("registers");

        assert!(registry.contains("counter"));
        assert_eq!(registry.names().collect::<Vec<_>>(), ["counter"]);

        let mut component = registry.instantiate("counter").expect("a component");
        futures_util::FutureExt::now_or_never(component.call(
            crate::component::Call {
                method: "increment".to_owned(),
                params: crate::component::Params::default(),
                metadata: serde_json::Map::new(),
            },
            &mut ComponentContext::mounting("id", "counter", None),
        ))
        .expect("ready")
        .expect("runs");
    }

    #[test]
    fn the_wire_fields_come_from_the_registered_type() {
        let mut registry = ComponentRegistry::new(LivewireConfig::default());
        registry.register::<Counter>("counter").expect("registers");

        let fields = registry.wire_fields("counter").expect("fields");

        assert_eq!(fields.iter().map(|field| field.name).collect::<Vec<_>>(), ["count"]);
        assert!(registry.wire_fields("other").is_none());
    }

    #[test]
    fn two_components_may_not_share_a_name() {
        let mut registry = ComponentRegistry::new(LivewireConfig::default());
        registry.register::<Counter>("counter").expect("registers");

        let error = registry.register::<Other>("counter").expect_err("duplicate");

        assert_eq!(
            error,
            RegistryError::DuplicateComponent {
                name: "counter".to_owned()
            }
        );
    }

    #[test]
    fn a_name_is_normalized_before_it_is_checked() {
        let mut registry = ComponentRegistry::new(LivewireConfig::default());

        registry.register::<Counter>("/pages/⚡counter").expect("registers");

        assert!(registry.contains("pages.counter"));
        assert!(!registry.contains("/pages/⚡counter"));
    }

    #[test]
    fn a_name_that_would_escape_its_path_is_rejected() {
        for name in ["", "..", "a..b", "pages/../../etc/passwd", ".hidden"] {
            assert!(normalize_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn a_namespace_separator_is_kept() {
        assert_eq!(normalize_name("pages::counter").expect("valid"), "pages::counter");
    }

    #[test]
    fn the_counting_emoji_and_its_variation_selector_are_stripped() {
        assert_eq!(normalize_name("⚡counter").expect("valid"), "counter");
        assert_eq!(normalize_name("⚡\u{FE0F}counter").expect("valid"), "counter");
        assert_eq!(
            normalize_name("pages.⚡\u{FE0E}counter").expect("valid"),
            "pages.counter"
        );
    }

    #[test]
    fn a_view_name_gets_the_emoji_before_its_last_segment_only() {
        assert_eq!(emoji_view_name("counter").as_deref(), Some("⚡counter"));
        assert_eq!(
            emoji_view_name("livewire.counter").as_deref(),
            Some("livewire.⚡counter")
        );
        assert_eq!(
            emoji_view_name("pkg::views.counter").as_deref(),
            Some("pkg::views.⚡counter")
        );
        assert_eq!(emoji_view_name("pkg::counter").as_deref(), Some("pkg::⚡counter"));
        assert_eq!(emoji_view_name("livewire.⚡counter"), None);
    }

    #[test]
    fn the_variant_is_the_other_spelling() {
        assert_eq!(emoji_variant("livewire.counter").as_deref(), Some("livewire.⚡counter"));
        assert_eq!(emoji_variant("livewire.⚡counter").as_deref(), Some("livewire.counter"));
        assert_eq!(
            emoji_variant("livewire.⚡\u{FE0F}counter").as_deref(),
            Some("livewire.counter")
        );
    }

    #[test]
    fn every_adapter_is_registered_by_default() {
        let registry = ComponentRegistry::new(LivewireConfig::default());

        for key in ["arr", "std", "str", "int", "float"] {
            assert!(registry.has_synth(key), "{key}");
        }
        assert!(!registry.has_synth("mdl"));
    }

    #[test]
    fn a_synthesizer_key_may_not_be_registered_twice() {
        let mut registry = ComponentRegistry::new(LivewireConfig::default());

        let error = registry
            .register_synth::<crate::synthesizers::Arr>()
            .expect_err("duplicate");

        assert_eq!(error, RegistryError::DuplicateSynth { key: "arr".to_owned() });
    }
}
