//! The pages that render Livewire components.

use laravel::prelude::*;
use laravel::routing::Params;
use laravel::view::View;
use serde_json::json;

/// Renders a component whose computed value is cached and whose rows load lazily.
pub async fn cached() -> View {
    view("livewire.cached-page", ())
}

/// Renders the counter page, which embeds the `counter` component.
pub async fn counter() -> View {
    view("livewire.counter-page", ())
}

/// Renders a component whose view file carries the counting emoji.
pub async fn emoji_view() -> View {
    view("livewire.emoji-view-page", ())
}

/// Renders a component whose view lives in an emoji-named directory.
pub async fn folder_view() -> View {
    view("livewire.folder-view-page", ())
}

/// Renders components whose views live in configured locations and namespaces.
pub async fn config_paths() -> View {
    view("livewire.config-paths-page", ())
}

/// Renders the island lab: one component whose islands update independently.
pub async fn island_lab() -> View {
    view("livewire.island-lab-page", ())
}

/// Renders a component whose view is found as the directory index.
pub async fn index_view() -> View {
    view("livewire.index-view-page", ())
}

/// Renders the same component twice, which proves a `@script` block runs once per page.
/// Renders a component that streams its action's output.
pub async fn streamer() -> View {
    view("livewire.streamer-page", ())
}

/// Renders a component that accepts one file.
pub async fn upload() -> View {
    view("livewire.upload-page", ())
}

/// Renders a parent whose value is bound to a child's modelable field.
pub async fn modelable() -> View {
    view("livewire.modelable-page", ())
}

/// Renders a component that holds an optional row and a list of rows by reference.
pub async fn model_shapes() -> View {
    view("livewire.model-shapes-page", ())
}

/// Renders a component that holds a model by reference.
pub async fn post_card() -> View {
    view("livewire.post-card-page", ())
}

/// Renders the first page of posts, which the component then pages through.
pub async fn post_list() -> laravel::Result<View> {
    use crate::models::Post;
    use laravel::prelude::*;

    let paginator = Post::query().order_by(Post::id.desc()).paginate(2).page(1).await?;
    let paginator = livewire::synthesizers::Paginator {
        items: paginator
            .items()
            .iter()
            .map(|post| crate::livewire::post_list::Row {
                id: post.id,
                title: post.title.clone(),
            })
            .collect(),
        last_page: paginator.last_page() as i64,
    };

    Ok(view("livewire.post-list-page", data! { paginator }))
}

/// Renders a parent that passes a reactive prop to a child.
pub async fn nested() -> View {
    view("livewire.nested-page", ())
}

/// Renders a component whose block is an island.
pub async fn ticker() -> View {
    view("livewire.ticker-page", ())
}

/// Renders a lazy component, whose first render is its placeholder.
pub async fn deferred() -> View {
    view("livewire.deferred-page", ())
}

/// Renders a component whose state is a form object.
pub async fn profile() -> View {
    view("livewire.profile-page", ())
}

pub async fn counter_pair() -> View {
    view("livewire.counter-pair", ())
}

/// Renders one demo component alone, for the documentation's embedded examples: no header, no
/// navigation, only the component and the runtime it needs.
pub async fn example(Params(demo): Params<String>) -> View {
    view("embed", json!({ "demo": demo }))
}
