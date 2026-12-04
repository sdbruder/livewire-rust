//! The routes the package registers: the browser's update endpoint, and the built runtime it loads.

use std::sync::Arc;

use laravel::container::Inject;
use laravel::http::{Response, StatusCode};
use laravel::routing::Routing;

use crate::assets::FrontendAssets;
use crate::frontend::Endpoints;

/// Registers every Livewire route on the application's routing definition.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the routes take the endpoints so the provider does not have to clone them"
)]
pub fn register(routing: &mut Routing, endpoints: Endpoints) {
    let prefix = endpoints.prefix().to_owned();
    let update = endpoints.update();

    routing.routes(move |route| {
        route.get(&format!("{prefix}/livewire.js"), livewire_js);
        route.get(&format!("{prefix}/livewire.min.js"), livewire_min_js);
        route.get(&format!("{prefix}/livewire.csp.min.js"), livewire_csp_min_js);
        route.get(&format!("{prefix}/livewire.min.js.map"), livewire_min_map);
        route.get(&format!("{prefix}/livewire.csp.min.js.map"), livewire_csp_min_map);
    });

    // The update endpoint always runs the `web` group, so the session and the CSRF check apply,
    // and always requires the browser runtime's headers.
    routing.web(move |route| {
        route.post(&update, crate::handlers::update);
    });
}

/// Serves the unminified runtime, which a debug page loads.
async fn livewire_js(assets: Inject<Arc<FrontendAssets>>) -> Response {
    serve("livewire.js", &assets)
}

/// Serves the minified runtime.
async fn livewire_min_js(assets: Inject<Arc<FrontendAssets>>) -> Response {
    serve("livewire.min.js", &assets)
}

/// Serves the minified CSP-safe runtime.
async fn livewire_csp_min_js(assets: Inject<Arc<FrontendAssets>>) -> Response {
    serve("livewire.csp.min.js", &assets)
}

/// Serves the minified runtime's source map.
async fn livewire_min_map(assets: Inject<Arc<FrontendAssets>>) -> Response {
    serve("livewire.min.js.map", &assets)
}

/// Serves the minified CSP-safe runtime's source map.
async fn livewire_csp_min_map(assets: Inject<Arc<FrontendAssets>>) -> Response {
    serve("livewire.csp.min.js.map", &assets)
}

fn serve(file: &str, assets: &FrontendAssets) -> Response {
    match assets.bundle(file) {
        Some(bytes) => {
            let content_type = if file.ends_with(".map") {
                "application/json"
            } else {
                "application/javascript; charset=utf-8"
            };

            let mut response = Response::new(bytes.to_vec());
            if let Ok(value) = content_type.parse() {
                response.headers_mut().insert("content-type", value);
            }
            if let Ok(value) = "public, max-age=31536000, immutable".parse() {
                response.headers_mut().insert("cache-control", value);
            }

            response
        }
        None => Response::new("").with_status(StatusCode::NOT_FOUND),
    }
}
