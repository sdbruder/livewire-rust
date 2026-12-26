//! A nested component the template gave no key keeps its instance across its parent's updates.

use std::sync::Arc;

use laravel::testing::prelude::*;
use livewire::component::Params;
use livewire::testing::Testable;
use livewire::{ComponentRegistry, LivewireComponent, component};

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
