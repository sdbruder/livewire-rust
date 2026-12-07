//! The Livewire homepage's podcast example, ported: a URL-bound search and a computed list.

use livewire::LivewireComponent;
use livewire::component;

/// One episode in the demo catalog.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Episode {
    /// The episode's title.
    pub title: String,
    /// The date the episode was published.
    pub published: String,
    /// The episode's length.
    pub duration: String,
}

impl Episode {
    /// The episodes the Livewire homepage previews.
    fn catalog() -> Vec<Self> {
        vec![
            Self::new("How to Finish Things", "Jan 15, 2026", "42 min"),
            Self::new("Nothing is Better Than Something", "Jan 8, 2026", "35 min"),
            Self::new("Do Work That Forces Other Work", "Dec 20, 2025", "51 min"),
            Self::new(
                "Start Your Day With the Work You're Avoiding Most",
                "Dec 12, 2025",
                "47 min",
            ),
        ]
    }

    fn new(title: &str, published: &str, duration: &str) -> Self {
        Self {
            title: title.to_owned(),
            published: published.to_owned(),
            duration: duration.to_owned(),
        }
    }

    /// The PHP example's `Episode::search($search)->get()`, over the demo catalog.
    fn search(query: &str) -> Vec<Self> {
        let query = query.trim().to_lowercase();

        Self::catalog()
            .into_iter()
            .filter(|episode| episode.title.to_lowercase().contains(&query))
            .collect()
    }
}

/// The podcast example: a search field bound to the URL and a computed episode list.
#[derive(Default, LivewireComponent)]
#[livewire(view = "livewire.podcast")]
pub struct Podcast {
    /// The search query, kept in `?search=`.
    #[livewire(url)]
    pub search: String,
}

#[component]
impl Podcast {
    /// The PHP example's `#[Computed] episodes()`.
    #[livewire(computed)]
    pub fn episodes(&self) -> Vec<Episode> {
        Episode::search(&self.search)
    }
}
