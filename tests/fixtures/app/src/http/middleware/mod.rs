mod handle_inertia_requests;

use laravel::http::{HeaderValue, Next, header, middleware};
use laravel::prelude::*;

pub use handle_inertia_requests::HandleInertiaRequests;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}

/// Lets the documentation site frame the embedded examples, and only it.
///
/// The route skips `SecurityHeaders`, which would otherwise send `X-Frame-Options: SAMEORIGIN`, and
/// this answers with the modern equivalent: `frame-ancestors` names the origins the docs are
/// served from - the old Pages host and livewirerust.com.
#[middleware]
pub async fn embed_frames(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors https://localdev.it https://livewirerust.com"),
    );
    response
}
