// src/http/handlers/page.rs — the component's own view is the document.
pub async fn lab(registry: Inject<Arc<ComponentRegistry>>) -> Response {
    let html = livewire::page::render_page(&registry, "lab-page", Params::default())
        .expect("the lab page renders");

    Response::new(Html::raw(html))
}

// src/livewire/guard.rs — a guard runs on every update of the page it names.
#[livewire::__private::async_trait]
impl PersistentMiddleware for PausedUpdates {
    async fn handle(&self, request: &Request, page: &PageContext) -> Option<Response> {
        if request.header("x-paused").is_some() && page.path == "/livewire/streamer" {
            return Some(Response::new("Paused").with_status(StatusCode::SERVICE_UNAVAILABLE));
        }

        None
    }
}
