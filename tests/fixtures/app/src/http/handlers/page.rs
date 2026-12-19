//! A page component's route: the component wraps itself in the configured layout.

use std::sync::Arc;

use laravel::container::Inject;
use laravel::view::Html;
use livewire::ComponentRegistry;
use livewire::component::Params;
use serde_json::{Map, json};

/// Answers with the feature lab: one page component that mounts every other demo.
pub async fn lab(registry: Inject<Arc<ComponentRegistry>>) -> Html {
    Html::raw(
        livewire::page::render_page(&registry, "lab-page", Params::default())
            .expect("the lab page renders"),
    )
}

/// Answers with the `page-deferred` component, whose body loads after the document.
pub async fn page_deferred(registry: Inject<Arc<ComponentRegistry>>) -> Html {
    let params = Params::Named(Map::from_iter([("title".to_owned(), json!("A deferred page"))]));
    Html::raw(
        livewire::page::render_page(&registry, "page-deferred", params)
            .expect("the deferred page renders"),
    )
}

/// Answers with the `page-demo` component rendered as a page.
pub async fn page_demo(registry: Inject<Arc<ComponentRegistry>>) -> Html {
    let params = Params::Named(Map::from_iter([("title".to_owned(), json!("A page component"))]));
    Html::raw(
        livewire::page::render_page(&registry, "page-demo", params)
            .expect("the page component renders"),
    )
}

/// Answers with a page that redirects from its mount hook.
pub async fn page_redirect(registry: Inject<Arc<ComponentRegistry>>) -> Html {
    Html::raw(
        livewire::page::render_page(&registry, "page-redirect", Params::default())
            .expect("the redirect page renders"),
    )
}
