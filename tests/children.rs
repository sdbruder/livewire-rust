//! A nested component the template gave no key keeps its instance across its parent's updates.

use std::sync::Arc;

use laravel::testing::prelude::*;
use livewire::component::{Call, Params};
use livewire::testing::Testable;
use livewire::{ComponentRegistry, LivewireComponent, component};
use serde_json::{Map, json};

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<p>child</p>")]
struct Child {
    count: i64,
}

#[component]
impl Child {}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>{{ step }}<livewire:child /><livewire:child /></div>")]
struct Parent {
    step: i64,
}

#[component]
impl Parent {
    pub fn bump(&mut self) {
        self.step += 1;
    }
}

fn app() -> Application {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/app"))
        .create()
}

#[laravel::test(app = app)]
async fn a_child_without_a_key_is_stubbed_on_every_update(_app: Application) {
    let mut registry = ComponentRegistry::new(Default::default());
    registry.register::<Child>("child").expect("registers");
    registry.register::<Parent>("parent").expect("registers");

    let mut parent = Testable::mount(Arc::new(registry), "parent", Params::default()).expect("mounts");
    let children = parent.snapshot().children();
    assert_eq!(children.len(), 2);

    for _ in 0..2 {
        parent.call("bump", Params::default()).await.expect("updates");

        assert_eq!(parent.snapshot().children(), children, "both children keep their IDs");
        assert_eq!(
            parent.html().matches("wire:snapshot=").count(),
            1,
            "only the parent carries a snapshot: {}",
            parent.html()
        );
    }
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<p>child {{ label }}</p>")]
struct Labelled {
    label: String,
}

#[component]
impl Labelled {
    pub fn mount(&mut self, label: String) {
        self.label = label;
    }
}

#[derive(Default, LivewireComponent)]
#[livewire(
    inline = "<div>{% if show %}<livewire:labelled label=\"a\" />{% endif %}<livewire:labelled label=\"b\" /></div>"
)]
struct Conditional {
    show: bool,
}

#[component]
impl Conditional {
    pub fn mount(&mut self) {
        self.show = true;
    }

    pub fn hide(&mut self) {
        self.show = false;
    }
}

#[laravel::test(app = app)]
async fn a_conditional_sibling_keeps_its_identity_and_prunes_the_removed_child(_app: Application) {
    let mut registry = ComponentRegistry::new(Default::default());
    registry.register::<Labelled>("labelled").expect("registers");
    registry.register::<Conditional>("conditional").expect("registers");

    let mut parent = Testable::mount(Arc::new(registry), "conditional", Params::default()).expect("mounts");
    let before = parent.snapshot().children();
    assert_eq!(before.len(), 2);

    let key_a = before
        .keys()
        .find(|key| key.ends_with("-0"))
        .expect("the first child's key");
    let key_b = before
        .keys()
        .find(|key| key.ends_with("-1"))
        .expect("the second child's key");
    let id_a = before[key_a][1].as_str().expect("the first child's ID").to_owned();
    let id_b = before[key_b][1].as_str().expect("the second child's ID").to_owned();

    parent.call("hide", Params::default()).await.expect("hides");

    let after = parent.snapshot().children();
    assert_eq!(after.len(), 1, "only the rendered child stays recorded");
    assert!(!after.contains_key(key_a), "the removed child is pruned");
    assert_eq!(after[key_b][1], id_b, "the remaining child keeps its ID");
    assert!(
        parent
            .html()
            .contains(&format!("wire:id=\"{id_b}\" wire:name=\"labelled\"")),
        "the remaining child's stub carries its ID: {}",
        parent.html()
    );
    assert!(
        !parent.html().contains(&format!("wire:id=\"{id_a}\"")),
        "the removed child's instance is gone"
    );
}

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div><livewire:child /></div>")]
struct Quiet {
    step: i64,
}

#[component]
impl Quiet {
    #[livewire(renderless)]
    pub fn quiet(&mut self) {}

    pub fn bump(&mut self) {
        self.step += 1;
    }
}

#[derive(Default, LivewireComponent)]
#[livewire(
    inline = "<div><livewire:child /><span data-step>{{ step }}</span>@island(name: 'log')<livewire:child />@endisland</div>"
)]
struct IslandParent {
    step: i64,
}

#[component]
impl IslandParent {
    pub fn tick(&mut self) {
        self.step += 1;
    }
}

#[laravel::test(app = app)]
async fn an_island_update_keeps_its_unrendered_siblings_and_keyless_child(_app: Application) {
    let mut registry = ComponentRegistry::new(Default::default());
    registry.register::<Child>("child").expect("registers");
    registry.register::<IslandParent>("island-parent").expect("registers");
    let registry = Arc::new(registry);

    let parent = Testable::mount(Arc::clone(&registry), "island-parent", Params::default()).expect("mounts");
    let before = parent.snapshot().children();
    assert_eq!(before.len(), 2, "the island child and its outside sibling mounted");
    let call = Call {
        method: "tick".to_owned(),
        params: Params::default(),
        metadata: Map::from_iter([("island".to_owned(), json!({"name": "log", "mode": "morph"}))]),
    };

    let updated = livewire::render::update(&registry, parent.snapshot(), Map::new(), vec![call], None)
        .await
        .expect("updates the island");

    assert_eq!(
        updated.snapshot.expect("snapshot").children(),
        before,
        "the island update keeps both children with their IDs"
    );
    assert!(updated.effects.contains_key("islandFragments"));
}

#[laravel::test(app = app)]
async fn a_skipped_render_keeps_the_previous_children(_app: Application) {
    let mut registry = ComponentRegistry::new(Default::default());
    registry.register::<Child>("child").expect("registers");
    registry.register::<Quiet>("quiet").expect("registers");

    let mut parent = Testable::mount(Arc::new(registry), "quiet", Params::default()).expect("mounts");
    let children = parent.snapshot().children();
    assert_eq!(children.len(), 1, "the child mounted");

    parent
        .call("quiet", Params::default())
        .await
        .expect("renders without markup");
    assert_eq!(
        parent.snapshot().children(),
        children,
        "a skipped render keeps the children"
    );

    parent.call("bump", Params::default()).await.expect("renders again");
    assert_eq!(
        parent.snapshot().children(),
        children,
        "the next render keeps the same child"
    );
}
