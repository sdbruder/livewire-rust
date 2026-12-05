//! Page actions a component inherits instead of writing by hand.
//!
//! A component implements [`WithPagination`] for its page state, marks its `#[component]` impl with
//! `paginate`, and the macro publishes `nextPage`, `previousPage`, `gotoPage`, and `resetPage`
//! from this trait. The trait itself does not know about a database: `load_page` is the
//! component's query, and the defaults only move and clamp `page`.

use crate::component::Result;

/// The page state and the reload hook behind the standard pagination actions.
#[async_trait::async_trait]
pub trait WithPagination: Send {
    /// The page the browser is on.
    fn page(&self) -> i64;
    /// The last page that exists.
    fn last_page(&self) -> i64;
    /// Records a page without fetching it.
    fn set_page(&mut self, page: i64);
    /// Fetches the rows of the page `set_page` recorded.
    async fn load_page(&mut self) -> Result<()>;

    /// Moves to `page`, clamped to the range that exists, and loads it.
    async fn goto_page(&mut self, page: i64) -> Result<()>
    where
        Self: Sized,
    {
        let page = page.clamp(1, self.last_page().max(1));
        self.set_page(page);
        self.load_page().await
    }

    /// Moves one page forward, clamped at the end.
    async fn next_page(&mut self) -> Result<()>
    where
        Self: Sized,
    {
        let next = self.page() + 1;
        self.goto_page(next).await
    }

    /// Moves one page back, clamped at the first page.
    async fn previous_page(&mut self) -> Result<()>
    where
        Self: Sized,
    {
        let previous = self.page() - 1;
        self.goto_page(previous).await
    }

    /// Returns to the first page and loads it.
    async fn reset_page(&mut self) -> Result<()>
    where
        Self: Sized,
    {
        self.goto_page(1).await
    }
}
