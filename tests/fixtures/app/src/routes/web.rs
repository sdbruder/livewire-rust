use laravel::prelude::*;

use crate::http::handlers::{livewire, page};

pub fn routes(route: &mut Router) {
    // The feature lab is the application: one page over every capability.
    route.get("/", page::lab);
    route.get("/livewire/cached", livewire::cached);
    route.get("/livewire/counter", livewire::counter);
    // A form submission that failed validation re-renders the same page, so the route answers POST too.
    route.post("/livewire/counter", livewire::counter);
    route.get("/livewire/counter-pair", livewire::counter_pair);
    route.get("/livewire/profile", livewire::profile);
    route.get("/livewire/deferred", livewire::deferred);
    route.get("/livewire/page-deferred", page::page_deferred);
    route.get("/livewire/ticker", livewire::ticker);
    route.get("/livewire/emoji-view", livewire::emoji_view);
    route.get("/livewire/config-paths", livewire::config_paths);
    route.get("/livewire/folder-view", livewire::folder_view);
    route.get("/livewire/islands", livewire::island_lab);
    route.get("/livewire/index-view", livewire::index_view);
    route.get("/livewire/nested", livewire::nested);
    route.get("/livewire/post-list", livewire::post_list);
    route.get("/livewire/post-card", livewire::post_card);
    route.get("/livewire/model-shapes", livewire::model_shapes);
    route.get("/livewire/modelable", livewire::modelable);
    route.get("/livewire/upload", livewire::upload);
    route.get("/livewire/streamer", livewire::streamer);
    // One component alone, for the documentation handbook.
    // The documentation frames these: skip `SecurityHeaders` and allow one parent origin.
    route
        .get("/examples/{demo}", livewire::example)
        .without_middleware::<laravel::http::middleware::SecurityHeaders>()
        .middleware(crate::http::middleware::embed_frames);
    // A non-HTML response a wire:navigate link must hand to the browser.
    route.get("/plain-text", async || {
        laravel::http::Response::new("plain text").with_header("content-type", "text/plain")
    });
    // The published links still name the old path.
    route.get("/livewire/lab", page::lab);
    route.get("/livewire/page-redirect", page::page_redirect);
    route
        .get("/livewire/page-demo", page::page_demo)
        .without_middleware::<laravel::http::middleware::SecurityHeaders>()
        .middleware(crate::http::middleware::embed_frames);

    route.fallback(async || laravel::abort(404));
}
