//! `#[livewire(url)]` fields read the query of the page they mount on.

use std::collections::BTreeMap;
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

#[derive(LivewireComponent)]
#[livewire(
    inline = "<div>[{{ search }}] {{ tags|join(\",\") }} {{ filters.status }} order={{ filters.order }} page={{ page }} choice=[{{ choice }}]</div>"
)]
struct Nested {
    #[livewire(url(as = "form.search"))]
    search: String,
    #[livewire(url)]
    tags: Vec<String>,
    #[livewire(url)]
    filters: BTreeMap<String, String>,
    #[livewire(url)]
    page: Option<i64>,
    #[livewire(url)]
    choice: Option<String>,
}

impl Default for Nested {
    fn default() -> Self {
        Self {
            search: String::new(),
            tags: vec!["first".to_owned(), "second".to_owned()],
            filters: BTreeMap::from([
                ("status".to_owned(), String::new()),
                ("order".to_owned(), "name".to_owned()),
            ]),
            page: Some(7),
            choice: Some("default".to_owned()),
        }
    }
}

#[component]
impl Nested {}

async fn results(registry: Inject<Arc<ComponentRegistry>>) -> laravel::Result<String> {
    livewire::render::mount(&registry, "results", Params::default(), None, Map::new())
        .map(|rendered| rendered.html)
        .map_err(|error| laravel::Error::msg(error.to_string()))
}

async fn nested(registry: Inject<Arc<ComponentRegistry>>) -> laravel::Result<String> {
    livewire::render::mount(&registry, "nested", Params::default(), None, Map::new())
        .map(|rendered| rendered.html)
        .map_err(|error| laravel::Error::msg(error.to_string()))
}

fn app() -> Application {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/app"))
        .with_providers(|providers| {
            providers.add(LivewireServiceProvider::new(|components: &mut ComponentRegistry| {
                components.register::<Results>("results").expect("registers");
                components.register::<Nested>("nested").expect("registers");
            }));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/results", results);
                route.get("/nested", nested);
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

#[laravel::test(app = app)]
async fn nested_and_bracketed_query_values_reach_url_fields(app: Application) {
    app.get(
        "/nested?form%5Bsearch%5D=hello&tags%5B%5D=alpha&tags%5B%5D=beta&filters%5Bstatus%5D=active&page=2&choice=hi",
    )
    .await
    .assert_ok()
    .assert_see("[hello] alpha,beta active order=name page=2 choice=[hi]");
}

#[laravel::test(app = app)]
async fn partial_bracket_values_merge_over_field_defaults(app: Application) {
    app.get("/nested?filters%5Bstatus%5D=active&tags%5B0%5D=only")
        .await
        .assert_ok()
        .assert_see("only,second active order=name page=7 choice=[default]");
}

#[laravel::test(app = app)]
async fn a_repeated_query_key_uses_the_last_value(app: Application) {
    app.get("/results?search=first&search=last&page=2")
        .await
        .assert_ok()
        .assert_see("[last] page 2");
}

#[laravel::test(app = app)]
async fn empty_and_null_query_values_keep_nullable_field_defaults(app: Application) {
    app.get("/nested?page=&choice=")
        .await
        .assert_ok()
        .assert_see("page=7 choice=[]");

    app.get("/nested?page=null&choice=null")
        .await
        .assert_ok()
        .assert_see("page=7 choice=[null]");

    app.get("/nested?page=2&choice=hi")
        .await
        .assert_ok()
        .assert_see("page=2 choice=[hi]");
}

#[laravel::test(app = app)]
async fn a_structured_query_value_is_ignored_by_a_string_field(app: Application) {
    app.get("/results?search%5Bfake%5D=x&page=2")
        .await
        .assert_ok()
        .assert_see("[] page 2");
}
