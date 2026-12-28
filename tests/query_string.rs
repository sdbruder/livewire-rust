//! `#[livewire(url)]` fields read the query of the page they mount on.

use std::sync::Arc;

use laravel::container::Inject;
use laravel::testing::prelude::*;
use livewire::component::Params;
use livewire::{ComponentRegistry, LivewireComponent, LivewireServiceProvider, component};
use serde_json::Map;

#[derive(Default, LivewireComponent)]
#[livewire(inline = "<div>[{{ search }}] page {{ page }}</div>")]
struct Results {
    #[livewire(url)]
    search: String,
    #[livewire(url)]
    page: i64,
}

#[component]
impl Results {}

async fn results(registry: Inject<Arc<ComponentRegistry>>) -> laravel::Result<String> {
    livewire::render::mount(&registry, "results", Params::default(), None, Map::new())
        .map(|rendered| rendered.html)
        .map_err(|error| laravel::Error::msg(error.to_string()))
}

fn app() -> Application {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/app"))
        .with_providers(|providers| {
            providers.add(LivewireServiceProvider::new(|components: &mut ComponentRegistry| {
                components.register::<Results>("results").expect("registers");
            }));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/results", results);
            });
        })
        .create()
}

#[laravel::test(app = app)]
async fn a_page_reads_its_own_query_and_not_the_one_it_was_linked_from(app: Application) {
    app.get("/results?search=new&page=2")
        .header("referer", "http://localhost/results?search=old&page=1")
        .await
        .assert_ok()
        .assert_see("[new] page 2");

    app.get("/results")
        .header("referer", "http://localhost/results?search=old&page=1")
        .await
        .assert_ok()
        .assert_see("[] page 0");
}

#[laravel::test(app = app)]
async fn a_text_field_keeps_a_query_value_that_reads_as_json(app: Application) {
    for search in ["2024", "true", "1.50"] {
        app.get(format!("/results?search={search}&page=2"))
            .await
            .assert_ok()
            .assert_see(&format!("[{search}] page 2"));
    }
}

#[laravel::test(app = app)]
async fn a_text_field_keeps_structured_and_scientific_query_text(app: Application) {
    for (query, expected) in [
        ("%5B123%5D", "[123]"),
        ("74350194073086909398128", "74350194073086909398128"),
        ("123456e7890", "123456e7890"),
        ("-123456e7890", "-123456e7890"),
    ] {
        app.get(format!("/results?search={query}&page=2"))
            .await
            .assert_ok()
            .assert_see(&format!("[{expected}] page 2"));
    }
}
