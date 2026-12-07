//! A list that pages through posts with the framework's paginator.

use laravel::Result;
use livewire::component;
use livewire::synthesizers::Paginator;
use livewire::{LivewireComponent, WithPagination};
use serde::{Deserialize, Serialize};

use crate::models::Post;

/// How many rows a page holds.
const PER_PAGE: u64 = 2;

/// One row of the list, which is what the component keeps rather than the model.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Row {
    /// The post's id.
    pub id: i64,
    /// The post's title.
    pub title: String,
}

/// A page of posts, with the actions that move between pages.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.post-list")]
pub struct PostList {
    /// The page the browser is on, which the URL carries.
    #[livewire(url(as = "page", use = "push", always_show = true))]
    pub page: i64,
    /// The rows of the current page and how many pages exist.
    #[livewire(synth(livewire::synthesizers::Paginator<Row>))]
    pub paginator: Paginator<Row>,
}

#[component(paginate)]
impl PostList {
    /// Keeps the page inside the pages that exist.
    pub fn mount(&mut self) {
        self.page = self.page.max(1);
        self.paginator.last_page = self.paginator.last_page.max(1);
    }

    /// Fetches the current page from the database.
    async fn load(&mut self) -> Result<()> {
        let paginator = Post::query()
            .order_by(Post::id.desc())
            .paginate(PER_PAGE)
            .page(self.page as u64)
            .await?;

        self.paginator = Paginator {
            items: paginator
                .items()
                .iter()
                .map(|post| Row {
                    id: post.id,
                    title: post.title.clone(),
                })
                .collect(),
            last_page: paginator.last_page() as i64,
        };

        Ok(())
    }
}

#[livewire::__private::async_trait]
impl WithPagination for PostList {
    fn page(&self) -> i64 {
        self.page
    }

    fn last_page(&self) -> i64 {
        self.paginator.last_page
    }

    fn set_page(&mut self, page: i64) {
        self.page = page;
    }

    async fn load_page(&mut self) -> livewire::component::Result<()> {
        self.load()
            .await
            .map_err(|error| livewire::error::LivewireError::Database {
                message: error.to_string(),
            })
    }
}
