//! The request's Livewire state, reached through the framework's context instead of a static.
//!
//! Upstream Livewire keeps its render stack, component stack, and pending effects in PHP statics and
//! weak maps, which one request can leak into another on a long-lived worker. Here one
//! [`LivewireRequest`] per request holds the same state, created on first use in the framework's
//! request-local store.
//!
//! The state is lock-protected, so never hold a guard across an `.await` or a nested render: take
//! what you need from the state, release the lock, then render.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::http::Response;
use laravel_core::context::{Context, Internals};
use serde_json::{Map, Value};

/// A file the browser downloads instead of rendering the component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// The file name the browser saves.
    pub name: String,
    /// The file's bytes.
    pub content: Vec<u8>,
    /// The file's media type, such as `text/csv`.
    pub content_type: String,
}

/// One chunk a streamed component sent before its final response.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    /// The component that streamed the chunk.
    pub id: String,
    /// The chunk's kind, such as `replace` or `append`.
    pub chunk_type: String,
    /// The chunk's content.
    pub content: String,
    /// Where the chunk goes: a CSS selector, or a target inside the component.
    pub mode: String,
    /// The selector the chunk replaces, or `None` for the component's own markup.
    pub selector: Option<String>,
    /// The island the chunk belongs to, or `None` for the component.
    pub island: Option<String>,
}

/// One nested component a parent rendered, as the parent's memo records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// The key the parent gave the child, or the key it was rendered under.
    pub key: String,
    /// The child's tag name, which the browser uses to find the element.
    pub tag: String,
    /// The child's instance ID.
    pub id: String,
}

/// The page a component was rendered from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageContext {
    /// The path the page was requested at, such as `/livewire/counter`.
    pub path: String,
    /// The method it was requested with.
    pub method: String,
    /// The origin it was requested from.
    pub origin: String,
}

/// One island an update targets, as the browser named it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IslandTarget {
    /// The island name the browser sent.
    pub name: String,
    /// The update mode: `morph`, `append`, or `prepend`.
    pub mode: String,
    /// Values that override the island scope for this call.
    pub with: Map<String, Value>,
}

/// What a component's current render is for, which decides what its islands do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IslandPhase {
    /// The component's first render: islands render, or show their placeholder when lazy.
    #[default]
    Mount,
    /// A full render of the component: islands are skipped unless they are `always`.
    Update,
    /// An island-only render: the target island's source is rendered, and islands inside it are
    /// skipped unless they are `always`.
    Island,
}

/// The state one component has within one request: what it rendered, and what it asks the browser
/// to do.
#[derive(Debug, Clone, Default)]
pub struct ComponentState {
    /// The component's registered name, such as `counter`.
    pub name: String,
    /// The ID of the component that rendered this one, when nested.
    pub parent: Option<String>,
    /// Effects the component added, keyed by effect name: `dispatches`, `listeners`, `url`,
    /// `xjs`, `js`, `redirect`, `download`, `scripts`, and the module keys.
    pub effects: Map<String, Value>,
    /// Memo entries the component added, such as `lazy`, `isolate`, `with`, `async`, `html`.
    pub memo: Map<String, Value>,
    /// The named params its parent passed this request, which a reactive prop reads back and an
    /// unchanged child skips on.
    pub provided_props: Option<Map<String, Value>>,
    /// The slot fragments this component stubbed a child with, sent so the browser can morph them.
    pub slot_fragments: Vec<String>,
    /// The nested components the current render recorded, in render order.
    pub children: Vec<Child>,
    /// The `@script` blocks this render ran, keyed by component name and template position, with
    /// the markup the browser executes.
    pub scripts: Vec<(String, String)>,
    /// The `@assets` blocks this render ran, with the markup the browser injects.
    pub assets: Vec<(String, String)>,
    /// The script keys the previous snapshot already ran, so they are not sent again.
    pub seen_scripts: Vec<String>,
    /// The asset keys the previous snapshot already ran.
    pub seen_assets: Vec<String>,
    /// What this render is for: the first render, a full update, or one island.
    pub island_phase: IslandPhase,
    /// The islands this update targets, by name, mode, and runtime values.
    pub island_targets: Vec<IslandTarget>,
    /// Whether the last render answered with island fragments only.
    pub island_rendered: bool,
    /// Whether the targeted island is loading for the first time, so islands inside it mount.
    pub island_mount: bool,
    /// The rendered island fragments this render inserts, keyed by token.
    pub island_html: Map<String, Value>,
    /// The islands the component's last render recorded, in source order as `(name, token)`.
    pub islands: Vec<(String, String)>,
    /// The slot fragments the component rendered for its parent, keyed by slot name.
    pub slots: Map<String, Value>,
    /// The validate errors the component's last validation produced.
    pub errors: Map<String, Value>,
    /// The file the component asked the browser to download.
    pub download: Option<Download>,
    /// The field values this component rendered, so a modelable child can be seeded from them.
    pub wire_data: Map<String, Value>,
    /// A modelable child's bindings: its field name to the parent's path.
    pub bindings: Map<String, Value>,
    /// The Alpine directive each binding uses, such as `wire:model` to `$parent.name`.
    pub bindings_directives: Map<String, Value>,
    /// Values the parent committed this request, applied to the child after its updates.
    pub seed: Option<Map<String, Value>>,
}

impl ComponentState {
    /// Adds `value` to the effect `name`, keeping a list when it is one.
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
                self.effects.insert(name.to_owned(), value);
            }
        }
    }
}

/// One item the update task sends to the response body while it runs.
#[derive(Debug)]
pub enum StreamItem {
    /// A frame the browser applies as it arrives.
    Frame(Value),
    /// The final response body, sent once the batch finishes.
    Payload(Vec<u8>),
    /// The batch failed before it could answer.
    Error(crate::error::LivewireError),
    /// A persistent guard refused the update.
    Refused(Response),
}

/// One request's mutable Livewire state.
#[derive(Debug, Default)]
pub struct LivewireRequest {
    components: Mutex<BTreeMap<String, ComponentState>>,
    /// The IDs of the components being rendered, outermost first.
    rendering: Mutex<Vec<String>>,
    /// The IDs of the components being mounted, outermost first.
    mounting: Mutex<Vec<String>>,
    /// Whether this batch already checked the client's checksum-failure allowance.
    checksum_checked: AtomicBool,
    /// Whether the response must tell the browser not to cache the page.
    back_button_cache_disabled: AtomicBool,
    /// Whether the request is being handled by the Livewire update endpoint.
    update_route: AtomicBool,
    /// The URL a component asked to redirect to while mounting outside the update endpoint.
    mount_redirect: Mutex<Option<String>>,
    /// The locale the current request renders with.
    locale: Mutex<Option<String>>,
    /// Whether the page rendered the styles or scripts itself.
    styles_rendered: AtomicBool,
    scripts_rendered: AtomicBool,
    /// Asset keys rendered in this request, so an `@assets` block renders once page-wide.
    rendered_assets: Mutex<BTreeSet<String>>,
    /// Asset markup the response reports, in render order, so the browser can inject it.
    response_assets: Mutex<Vec<(String, String)>>,
    /// Components mounted during this request that ship a script module, so the updating root
    /// component can announce them as `childScriptModules`.
    mounted_modules: Mutex<Vec<(String, u32)>>,
    /// The chunks a streamed action sent.
    streams: Mutex<Vec<Stream>>,
    /// The sink the response body reads while an update runs, when the handler streams it.
    stream_sink: Mutex<Option<tokio::sync::mpsc::UnboundedSender<StreamItem>>>,
    /// Computed property values memoized for this request, keyed by `{component id}:{name}`.
    computed: Mutex<BTreeMap<String, Value>>,
    /// The computed properties this request calculated rather than read from the cache, so a
    /// cache hit is not written back and its lifetime is not refreshed.
    fresh_computed: Mutex<BTreeSet<String>>,
    /// The nested components each component's previous snapshot held, so a render can stub them
    /// and a skipped render can keep them.
    previous_children: Mutex<BTreeMap<String, Vec<Child>>>,
    /// The children stubbed this request, by child ID, with the parent ID and key that stubbed them.
    stubbed_children: Mutex<BTreeMap<String, (String, String)>>,
    /// The child IDs a parent's render removed this request, so their own update skips its render.
    removed_children: Mutex<BTreeSet<String>>,
    /// Values the route's persistent middleware resolved, so the batch reuses them.
    persistent: Mutex<Map<String, Value>>,
    /// The HTTP request being handled, so an action can read the signed-in user or a service.
    http: Mutex<Option<Arc<laravel::http::Request>>>,
    /// The page a component was rendered from, which an update replays.
    page: Mutex<Option<PageContext>>,
}

impl LivewireRequest {
    /// The request's state, created on first use, or `None` outside a request.
    ///
    /// # Panics
    ///
    /// Panics when the request-local store is unavailable, which only happens outside the
    /// application.
    #[must_use]
    pub fn current() -> Option<Arc<Self>> {
        Some(Context::current()?.local::<Self>())
    }

    /// Clears the request-local state, so an in-process harness starts a fresh request.
    pub(crate) fn reset(&self) {
        Self::lock(&self.components).clear();
        Self::lock(&self.rendering).clear();
        Self::lock(&self.mounting).clear();
        self.checksum_checked.store(false, Ordering::Relaxed);
        self.back_button_cache_disabled.store(false, Ordering::Relaxed);
        self.update_route.store(false, Ordering::Relaxed);
        *Self::lock(&self.mount_redirect) = None;
        *Self::lock(&self.locale) = None;
        self.styles_rendered.store(false, Ordering::Relaxed);
        self.scripts_rendered.store(false, Ordering::Relaxed);
        Self::lock(&self.rendered_assets).clear();
        Self::lock(&self.response_assets).clear();
        Self::lock(&self.mounted_modules).clear();
        Self::lock(&self.streams).clear();
        *Self::lock(&self.stream_sink) = None;
        Self::lock(&self.computed).clear();
        Self::lock(&self.fresh_computed).clear();
        Self::lock(&self.previous_children).clear();
        Self::lock(&self.stubbed_children).clear();
        Self::lock(&self.removed_children).clear();
        Self::lock(&self.persistent).clear();
        *Self::lock(&self.http) = None;
        *Self::lock(&self.page) = None;
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Marks the response as uncacheable, so the browser cannot serve it from history.
    pub fn disable_back_button_cache(&self) {
        self.back_button_cache_disabled.store(true, Ordering::Relaxed);
    }

    /// Stops the response from carrying the no-cache headers.
    pub fn enable_back_button_cache(&self) {
        self.back_button_cache_disabled.store(false, Ordering::Relaxed);
    }

    /// Whether the response must carry the no-cache headers.
    #[must_use]
    pub fn back_button_cache_disabled(&self) -> bool {
        self.back_button_cache_disabled.load(Ordering::Relaxed)
    }

    /// Marks this request as going through the Livewire update endpoint.
    pub fn set_update_route(&self) {
        self.update_route.store(true, Ordering::Relaxed);
    }

    /// Whether this request is going through the Livewire update endpoint.
    #[must_use]
    pub fn is_update_route(&self) -> bool {
        self.update_route.load(Ordering::Relaxed)
    }

    /// Records a mount-time redirect for the HTTP response middleware to answer with.
    pub fn set_mount_redirect(&self, to: impl Into<String>) {
        *Self::lock(&self.mount_redirect) = Some(to.into());
    }

    /// Takes the mount-time redirect, if a component asked for one.
    #[must_use]
    pub fn take_mount_redirect(&self) -> Option<String> {
        Self::lock(&self.mount_redirect).take()
    }

    /// Sets the locale this request renders with.
    pub fn set_locale(&self, locale: impl Into<String>) {
        *Self::lock(&self.locale) = Some(locale.into());
    }

    /// The locale this request renders with.
    #[must_use]
    pub fn locale(&self) -> Option<String> {
        Self::lock(&self.locale).clone()
    }

    /// Marks a component as mounting, and returns a guard that unmarks it when dropped.
    pub fn push_mounting(&self, id: &str) -> StackGuard<'_> {
        let mut stack = Self::lock(&self.mounting);
        let parent = stack.last().cloned();
        stack.push(id.to_owned());
        drop(stack);

        if let Some(state) = Self::lock(&self.components).get_mut(id) {
            state.parent = parent;
        }

        StackGuard { stack: &self.mounting }
    }

    /// The component that is mounting now, which is the parent of a component being mounted inside
    /// it.
    #[must_use]
    pub fn mounting(&self) -> Option<String> {
        Self::lock(&self.mounting).last().cloned()
    }

    /// Marks a component as rendering, and returns a guard that unmarks it when dropped.
    pub fn push_rendering(&self, id: &str) -> StackGuard<'_> {
        Self::lock(&self.rendering).push(id.to_owned());
        StackGuard { stack: &self.rendering }
    }

    /// The component that is rendering now.
    #[must_use]
    pub fn rendering(&self) -> Option<String> {
        Self::lock(&self.rendering).last().cloned()
    }

    /// How many components are rendering, which is the depth a nested render reports.
    #[must_use]
    pub fn render_depth(&self) -> usize {
        Self::lock(&self.rendering).len()
    }

    /// Registers a component's state, replacing any state under the same ID.
    pub fn register(&self, id: &str, state: ComponentState) {
        Self::lock(&self.components).insert(id.to_owned(), state);
    }

    /// Remembers the page this request rendered, which a mount records and an update replays.
    pub fn remember_page(&self, path: &str, method: &str, origin: &str) {
        *Self::lock(&self.page) = Some(PageContext {
            path: path.to_owned(),
            method: method.to_owned(),
            origin: origin.to_owned(),
        });
    }

    /// The page this request rendered, when one did.
    #[must_use]
    pub fn page(&self) -> Option<PageContext> {
        Self::lock(&self.page).clone()
    }

    /// Reads a component's state.
    pub fn read<T>(&self, id: &str, read: impl FnOnce(&ComponentState) -> T) -> Option<T> {
        Self::lock(&self.components).get(id).map(read)
    }

    /// Takes the values a parent committed for a modelable child, if any arrived this request.
    pub fn take_seed(&self, id: &str) -> Option<Map<String, Value>> {
        let mut components = Self::lock(&self.components);
        components.get_mut(id).and_then(|state| state.seed.take())
    }

    /// Changes a component's state, creating it when the component is not registered yet.
    pub fn change(&self, id: &str, change: impl FnOnce(&mut ComponentState)) {
        let mut components = Self::lock(&self.components);
        change(components.entry(id.to_owned()).or_default());
    }

    /// Whether any component rendered in this request, which decides whether the page needs the
    /// runtime at all.
    #[must_use]
    pub fn has_rendered(&self) -> bool {
        !Self::lock(&self.components).is_empty()
    }

    /// Forgets a component's state, after its last render.
    pub fn forget(&self, id: &str) {
        Self::lock(&self.components).remove(id);
        Self::lock(&self.previous_children).remove(id);
    }

    /// Records that a component rendered a nested component.
    pub fn add_child(&self, parent: &str, child: Child) {
        self.change(parent, |state| {
            if let Some(existing) = state.children.iter_mut().find(|existing| existing.key == child.key) {
                *existing = child;
            } else {
                state.children.push(child);
            }
        });
    }

    /// The nested components the current render recorded.
    #[must_use]
    pub fn children(&self, parent: &str) -> Vec<Child> {
        self.read(parent, |state| state.children.clone()).unwrap_or_default()
    }

    /// Starts a new render of a component, remembering the children its previous snapshot held.
    pub fn set_previous_children(&self, parent: &str, children: Vec<Child>) {
        self.change(parent, |state| state.children.clear());
        Self::lock(&self.previous_children).insert(parent.to_owned(), children);
    }

    /// The nested components the component's previous snapshot held.
    #[must_use]
    pub fn previous_children(&self, parent: &str) -> Vec<Child> {
        Self::lock(&self.previous_children)
            .get(parent)
            .cloned()
            .unwrap_or_default()
    }

    /// Keeps the previous children a skipped render did not meet.
    pub fn keep_previous_children(&self, parent: &str) {
        let previous = self.previous_children(parent);

        self.change(parent, |state| {
            for child in previous {
                if !state.children.iter().any(|current| current.key == child.key) {
                    state.children.push(child);
                }
            }
        });
    }

    /// Records the parent and key that stubbed a child this request.
    pub fn stub_child(&self, id: &str, parent: &str, key: &str) {
        Self::lock(&self.stubbed_children).insert(id.to_owned(), (parent.to_owned(), key.to_owned()));
    }

    /// The parent and key that stubbed a child this request, when it was stubbed.
    #[must_use]
    pub fn stubbed_child(&self, id: &str) -> Option<(String, String)> {
        Self::lock(&self.stubbed_children).get(id).cloned()
    }

    /// Records the children a parent's normal render no longer met.
    pub fn record_removed_children(&self, parent: &str) {
        let previous = self.previous_children(parent);
        let current = self.children(parent);

        let removed: Vec<String> = previous
            .into_iter()
            .filter(|child| !current.iter().any(|now| now.key == child.key || now.id == child.id))
            .map(|child| child.id)
            .collect();

        let mut children = Self::lock(&self.removed_children);
        children.extend(removed);
    }

    /// Whether a child was removed by its parent in this request, consuming the mark.
    pub fn take_removed_child(&self, id: &str) -> bool {
        Self::lock(&self.removed_children).remove(id)
    }

    /// Records an asset and its markup once per request, returning whether it is new.
    pub fn add_asset(&self, asset: &str, html: &str) -> bool {
        if !self.first_asset_render(asset) {
            return false;
        }

        Self::lock(&self.response_assets).push((asset.to_owned(), html.to_owned()));
        true
    }

    /// Takes the assets the response reports, in the order they were rendered.
    #[must_use]
    pub fn take_assets(&self) -> Vec<(String, String)> {
        let mut assets = Self::lock(&self.response_assets);
        std::mem::take(&mut *assets)
    }

    /// The asset markup a page response injects into its head, in render order.
    #[must_use]
    pub fn assets_html(&self) -> String {
        let assets = Self::lock(&self.response_assets);
        assets
            .iter()
            .map(|(_, html)| html.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Records that a component with a script module mounted in this request, so an updating root
    /// component can announce it. A later hash for the same component replaces the earlier one.
    pub fn announce_module(&self, name: &str, hash: u32) {
        let mut modules = Self::lock(&self.mounted_modules);

        if let Some(existing) = modules.iter_mut().find(|(existing, _)| existing == name) {
            existing.1 = hash;
        } else {
            modules.push((name.to_owned(), hash));
        }
    }

    /// Takes the modules announced in this request, in mount order.
    #[must_use]
    pub fn take_modules(&self) -> Vec<(String, u32)> {
        std::mem::take(&mut *Self::lock(&self.mounted_modules))
    }

    /// Records that the page called `livewire_styles()` itself, so the response does not add them
    /// again.
    pub fn mark_styles_rendered(&self) {
        self.styles_rendered.store(true, Ordering::Release);
    }

    /// Whether the page called `livewire_styles()` itself.
    #[must_use]
    pub fn styles_rendered(&self) -> bool {
        self.styles_rendered.load(Ordering::Acquire)
    }

    /// Records that the page called `livewire_scripts()` itself, so the response does not add them
    /// again.
    pub fn mark_scripts_rendered(&self) {
        self.scripts_rendered.store(true, Ordering::Release);
    }

    /// Whether the page called `livewire_scripts()` itself.
    #[must_use]
    pub fn scripts_rendered(&self) -> bool {
        self.scripts_rendered.load(Ordering::Acquire)
    }

    /// Marks an asset as rendered in this request, returning `false` when it already was.
    pub fn first_asset_render(&self, asset: &str) -> bool {
        Self::lock(&self.rendered_assets).insert(asset.to_owned())
    }

    /// Installs the sink the update task writes frames to, so the response body can send them as
    /// they are produced.
    pub fn set_stream_sink(&self, sink: tokio::sync::mpsc::UnboundedSender<StreamItem>) {
        *Self::lock(&self.stream_sink) = Some(sink);
    }

    /// Drops the sink, so the receiver sees the channel close after the final item.
    pub fn clear_stream_sink(&self) {
        *Self::lock(&self.stream_sink) = None;
    }

    /// Sends a frame to the response body, when the handler is streaming this request.
    pub fn emit_stream(&self, frame: Value) {
        if let Some(sink) = Self::lock(&self.stream_sink).as_ref() {
            let _ = sink.send(StreamItem::Frame(frame));
        }
    }

    /// Records a streamed chunk.
    pub fn add_stream(&self, stream: Stream) {
        Self::lock(&self.streams).push(stream);
    }

    /// Takes the streamed chunks, in the order they were sent.
    #[must_use]
    pub fn take_streams(&self) -> Vec<Stream> {
        std::mem::take(&mut *Self::lock(&self.streams))
    }

    /// Whether anything streamed, so the response is an event stream.
    #[must_use]
    pub fn is_streaming(&self) -> bool {
        !Self::lock(&self.streams).is_empty()
    }

    /// The memoized value of a computed property, if this request computed it already.
    #[must_use]
    pub fn computed(&self, component: &str, name: &str) -> Option<Value> {
        Self::lock(&self.computed).get(&format!("{component}:{name}")).cloned()
    }

    /// Memoizes a computed property's value for the rest of the request.
    pub fn set_computed(&self, component: &str, name: &str, value: Value) {
        Self::lock(&self.computed).insert(format!("{component}:{name}"), value);
    }

    /// Forgets a computed property, so the next read recomputes it.
    pub fn forget_computed(&self, component: &str, name: &str) {
        Self::lock(&self.computed).remove(&format!("{component}:{name}"));
        Self::lock(&self.fresh_computed).remove(&format!("{component}:{name}"));
    }

    /// Records that this request calculated a computed property instead of reading it from the
    /// cache.
    pub fn mark_computed_fresh(&self, component: &str, name: &str) {
        Self::lock(&self.fresh_computed).insert(format!("{component}:{name}"));
    }

    /// Whether this request calculated a computed property, so its value is worth writing back to
    /// the cache. A value read from the cache is left alone, keeping its original lifetime.
    #[must_use]
    pub fn computed_is_fresh(&self, component: &str, name: &str) -> bool {
        Self::lock(&self.fresh_computed).contains(&format!("{component}:{name}"))
    }

    /// Whether this request already checked the client's checksum-failure allowance. The batch
    /// checks once, however many components it updates.
    #[must_use]
    pub fn first_checksum_check(&self) -> bool {
        !self.checksum_checked.swap(true, Ordering::AcqRel)
    }

    /// Keeps the HTTP request being handled, so an action can reach it.
    pub fn set_http_request(&self, request: Arc<laravel::http::Request>) {
        *Self::lock(&self.http) = Some(request);
    }

    /// The HTTP request being handled, or `None` outside a request.
    #[must_use]
    pub fn http_request(&self) -> Option<Arc<laravel::http::Request>> {
        Self::lock(&self.http).clone()
    }

    /// Records a value the route's persistent middleware resolved.
    pub fn set_persistent(&self, key: &str, value: Value) {
        Self::lock(&self.persistent).insert(key.to_owned(), value);
    }

    /// Reads a value the route's persistent middleware resolved.
    #[must_use]
    pub fn persistent(&self, key: &str) -> Option<Value> {
        Self::lock(&self.persistent).get(key).cloned()
    }
}

/// Pops a stack when dropped, so a failed render cannot leave a component on it.
#[derive(Debug)]
pub struct StackGuard<'a> {
    stack: &'a Mutex<Vec<String>>,
}

impl Drop for StackGuard<'_> {
    fn drop(&mut self) {
        LivewireRequest::lock(self.stack).pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_render_stack_pops_even_when_a_render_fails() {
        let request = LivewireRequest::default();
        {
            let _outer = request.push_rendering("a");
            assert_eq!(request.rendering().as_deref(), Some("a"));
            assert_eq!(request.render_depth(), 1);
            let inner = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _inner = request.push_rendering("b");
                assert_eq!(request.render_depth(), 2);
                panic!("the component's view failed");
            }));
            assert!(inner.is_err());
        }
        assert_eq!(request.render_depth(), 0);
    }

    #[test]
    fn a_mounting_component_records_its_parent() {
        let request = LivewireRequest::default();
        request.register("parent", ComponentState::default());
        request.register("child", ComponentState::default());

        {
            let _parent = request.push_mounting("parent");
            assert_eq!(request.mounting().as_deref(), Some("parent"));
            {
                let _child = request.push_mounting("child");
                assert_eq!(request.mounting().as_deref(), Some("child"));
            }
        }

        assert_eq!(request.mounting(), None);
        assert_eq!(
            request.read("child", |state| state.parent.clone()),
            Some(Some("parent".to_owned()))
        );
    }

    #[test]
    fn child_records_replace_by_key_and_keep_order() {
        let request = LivewireRequest::default();
        request.register("parent", ComponentState::default());

        for (key, id) in [("a", "1"), ("b", "2")] {
            request.add_child(
                "parent",
                Child {
                    key: key.to_owned(),
                    tag: "div".to_owned(),
                    id: id.to_owned(),
                },
            );
        }
        request.add_child(
            "parent",
            Child {
                key: "a".to_owned(),
                tag: "div".to_owned(),
                id: "3".to_owned(),
            },
        );

        let children = request.children("parent");
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].id, "3");
        assert_eq!(children[1].id, "2");
    }

    #[test]
    fn assets_and_scripts_render_once_per_request() {
        let request = LivewireRequest::default();

        assert!(request.first_asset_render("inline.css"));
        assert!(!request.first_asset_render("inline.css"));

        assert!(request.add_asset("chart.js", "<script></script>"));
        assert!(!request.add_asset("chart.js", "<script>other</script>"));
        assert_eq!(
            request.take_assets(),
            [("chart.js".to_owned(), "<script></script>".to_owned())]
        );
        assert!(request.take_assets().is_empty());
    }

    #[test]
    fn the_checksum_allowance_is_checked_once_per_batch() {
        let request = LivewireRequest::default();

        assert!(request.first_checksum_check());
        assert!(!request.first_checksum_check());
    }

    #[test]
    fn effects_collect_into_lists() {
        let mut state = ComponentState::default();

        state.push_effect("dispatches", Value::from("first"));
        state.push_effect("dispatches", Value::from("second"));

        assert_eq!(state.effects["dispatches"], serde_json::json!(["first", "second"]));
    }

    #[test]
    fn computed_values_are_keyed_by_component_and_name() {
        let request = LivewireRequest::default();

        request.set_computed("a", "total", Value::from(1));
        request.set_computed("b", "total", Value::from(2));

        assert_eq!(request.computed("a", "total"), Some(Value::from(1)));
        assert_eq!(request.computed("b", "total"), Some(Value::from(2)));

        request.forget_computed("a", "total");
        assert_eq!(request.computed("a", "total"), None);
        assert_eq!(request.computed("b", "total"), Some(Value::from(2)));
    }
}
