//! A guard that runs on updates, keyed by the page the component was mounted from.

use laravel::http::{Request, Response, StatusCode};
use livewire::context::PageContext;
use livewire::persistent::PersistentMiddleware;

/// Refuses updates to the streaming page while the request says the page is paused.
///
/// A real guard would read the session or the signed-in user; the header keeps the demonstration
/// deterministic without a login.
pub struct PausedUpdates;

#[livewire::__private::async_trait]
impl PersistentMiddleware for PausedUpdates {
    async fn handle(&self, request: &Request, page: &PageContext) -> Option<Response> {
        if request.header("x-paused").is_some() && page.path == "/livewire/streamer" {
            return Some(Response::new("Paused").with_status(StatusCode::SERVICE_UNAVAILABLE));
        }

        None
    }
}
