# Pages, guards, and navigation

A component's page is part of its snapshot. At mount, the `RememberPage` middleware records the
request's path, method, and origin in `memo`; an update carries them back. Every request that
renders a page is recorded, whatever its method, so a page that a form submission re-renders keeps
its context. The Livewire endpoints are excluded: the browser marks them with `X-Livewire`, and
they render no page.

## Guards that outlive the page

A route's middleware runs when the page is requested, and never again. The browser then drives the
component through `/livewire/update`, which is not that route. Register a
`livewire::persistent::PersistentMiddleware` to check every update:

```rust
use laravel::http::{Request, Response, StatusCode};
// `Request::user::<U>()` comes from the auth module; import it where you build the guard.
use livewire::context::PageContext;
use livewire::persistent::PersistentMiddleware;

pub struct SignedIn;

#[livewire::__private::async_trait]
impl PersistentMiddleware for SignedIn {
    async fn handle(&self, request: &Request, page: &PageContext) -> Option<Response> {
        let user = request.user::<crate::models::User>().await.ok().flatten();

        if page.path == "/dashboard" && user.is_none() {
            return Some(Response::new("").with_status(StatusCode::UNAUTHORIZED));
        }

        None
    }
}

// In the provider, after the components:
components.persistent(SignedIn);
```

Guards run in registration order, before the component renders; the first response that answers
ends the update with it. The page context is the one recorded at mount, so a guard can switch on the
route the component belongs to.

## Origin

An update whose `Origin` header names another site is refused with `404`, even when its checksum is
valid: a snapshot belongs to the page it was rendered on. An update without the header, as older
browsers send, falls back to the host it was addressed to.

## Navigation

`wire:navigate` is the client's: it swaps the body of a plain `GET` response and restores history.
The server answers an ordinary page, as upstream does.
