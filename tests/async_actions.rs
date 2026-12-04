//! An `async fn` action runs to completion, not merely to the future's construction.

use livewire::component::{Call, Component, ComponentContext, Params};
use livewire::{LivewireComponent, component};
use serde_json::Map;

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div></div>")]
struct Slow {
    done: i64,
}

#[component]
impl Slow {
    pub async fn finish(&mut self) {
        // No I/O, but an async body: the only way this runs is if the dispatch awaits it.
        tokio::task::yield_now().await;
        self.done += 1;
    }
}

#[tokio::test]
async fn an_async_action_is_awaited() {
    let mut slow = Slow::default();
    let mut context = ComponentContext::mounting("id", "slow", None);
    let call = Call {
        method: "finish".to_owned(),
        params: Params::default(),
        metadata: Map::new(),
    };

    Component::call(&mut slow, call, &mut context)
        .await
        .expect("the action runs");

    assert_eq!(slow.done, 1, "the body ran, so the dispatch awaited the future");
}
