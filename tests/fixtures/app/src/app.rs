use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};
use livewire::LivewireServiceProvider;

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        // The lazy placeholder is a view, so the demo shows a skeleton instead of an empty box.
        .with_config(|config, _| {
            let mut livewire = config.get::<livewire::LivewireConfig>().cloned().unwrap_or_default();
            livewire.component_placeholder = Some("livewire.placeholder".to_owned());
            livewire.legacy_model_binding = true;
            livewire.component_locations.push("resources/views/alt".to_owned());
            livewire
                .component_namespaces
                .insert("custom".to_owned(), "resources/views/custom".to_owned());
            config.set(livewire);
        })
        // An upload the browser never finished is nobody's after its signed URL expires, so the
        // temporary directory is pruned daily.
        .with_schedule(|schedule, _| {
            schedule
                .call(|| async {
                    let _ = livewire::uploads::prune(
                        std::path::Path::new("storage/app/private/livewire-tmp"),
                        std::time::Duration::from_secs(24 * 60 * 60),
                    )
                    .await;
                })
                .name("livewire:prune-uploads")
                .daily();
        })
        .with_providers(|providers| {
            providers.add(LivewireServiceProvider::new(
                |components: &mut livewire::ComponentRegistry| {
                    components
                        .register::<crate::livewire::cached::Cached>("cached")
                        .expect("the cached component is registered once");
                    components
                        .register::<crate::livewire::configured_paths::AlternateCard>("alternate-card")
                        .expect("the alternate location component is registered once");
                    components
                        .register::<crate::livewire::configured_paths::NamespacedCard>("namespaced-card")
                        .expect("the namespaced component is registered once");
                    components
                        .register::<crate::livewire::counter::Counter>("counter")
                        .expect("the counter component is registered once");
                    components
                        .register::<crate::livewire::podcast::Podcast>("podcast")
                        .expect("the podcast component is registered once");
                    components
                        .register::<crate::livewire::profile::Profile>("profile")
                        .expect("the profile component is registered once");
                    components
                        .register::<crate::livewire::deferred::Deferred>("deferred")
                        .expect("the deferred component is registered once");
                    components
                        .register::<crate::livewire::ticker::Ticker>("ticker")
                        .expect("the ticker component is registered once");
                    components
                        .register::<crate::livewire::emoji_view::EmojiView>("emoji-view")
                        .expect("the emoji view component is registered once");
                    components
                        .register::<crate::livewire::emoji_view::FolderView>("folder-view")
                        .expect("the emoji directory component is registered once");
                    components
                        .register::<crate::livewire::island_lab::IslandLab>("island-lab")
                        .expect("the island lab is registered once");
                    components
                        .register::<crate::livewire::index_view::IndexView>("index-view")
                        .expect("the index view is registered once");
                    components
                        .register::<crate::livewire::page_demo::PageDemo>("page-demo")
                        .expect("the page component is registered once");
                    components
                        .register::<crate::livewire::page_redirect::PageRedirect>("page-redirect")
                        .expect("the redirect page is registered once");
                    components
                        .register::<crate::livewire::page_deferred::PageDeferred>("page-deferred")
                        .expect("the deferred page component is registered once");
                    components
                        .register::<crate::livewire::nested::NestedWrapper>("nested-wrapper")
                        .expect("the wrapper is registered once");
                    components
                        .register::<crate::livewire::nested::NestedChild>("nested-child")
                        .expect("the child is registered once");
                    components
                        .register::<crate::livewire::post_list::PostList>("post-list")
                        .expect("the post list is registered once");
                    components
                        .register::<crate::livewire::modelable::Modelable>("modelable")
                        .expect("the modelable parent is registered once");
                    components
                        .register::<crate::livewire::modelable::ModelableField>("modelable-field")
                        .expect("the modelable child is registered once");
                    components
                        .register::<crate::livewire::model_shapes::ModelShapes>("model-shapes")
                        .expect("the model shapes are registered once");
                    components
                        .register::<crate::livewire::post_card::PostCard>("post-card")
                        .expect("the post card is registered once");
                    components
                        .register::<crate::livewire::upload::Upload>("upload")
                        .expect("the upload component is registered once");
                    components
                        .register::<crate::livewire::streamer::Streamer>("streamer")
                        .expect("the streamer is registered once");
                    components
                        .register::<crate::livewire::lab::LabPage>("lab-page")
                        .expect("the lab page is registered once");
                    components
                        .register::<crate::livewire::lab::LabEffects>("lab-effects")
                        .expect("the effects demo is registered once");
                    components
                        .register::<crate::livewire::locale::LocaleDemo>("locale")
                        .expect("the locale demo is registered once");
                    components
                        .register::<crate::livewire::lab::LabTeleport>("lab-teleport")
                        .expect("the teleport demo is registered once");
                    components.persistent(crate::livewire::guard::PausedUpdates);
                    // One check any action can name; the test sends `x-open: 1` to pass it.
                    components.gate("counter-open", |request| async move {
                        request
                            .and_then(|request| request.header("x-open").map(str::to_owned))
                            .is_some_and(|value| value == "1")
                    });
                    // The live lab's button: the passing gate is visible in the browser, and the
                    // missing and refusing gates stay in the HTTP tests.
                    components.gate("counter-live", |_request| async { true });
                    // `{{ code("rust", "01-counter.rs") }}` highlights a lab snippet.
                    components.templates(crate::highlight::register);
                },
            ));
        })
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            // nginx terminates TLS on this host, so the forwarded scheme is what the browser used;
            // without this, a page records an http origin and its updates look cross-origin.
            middleware.trust_proxies(["127.0.0.1", "::1"]);
            // `SecurityHeaders` sends X-Frame-Options; it moves into the web group so the
            // documentation's embedded examples can opt out and allow exactly one parent origin.
            middleware
                .remove::<laravel::http::middleware::SecurityHeaders>()
                .web(|web| {
                    web.prepend(laravel::http::middleware::SecurityHeaders)
                        .append(inertia::middleware(HandleInertiaRequests))
                        .append(example_middleware);
                })
                // The API group is outside the web group, so it needs the headers named again.
                .api(|api| {
                    api.prepend(laravel::http::middleware::SecurityHeaders);
                });
        })
}

pub fn create() -> Application {
    configure().create()
}
