// The page's own query string, and what survives a reload.
#[livewire(url(as = "q", use = "replace"))]
pub search: String,

#[livewire(url(as = "page", use = "push", always_show = true, except = "keep"))]
pub page: i64,

#[livewire(session(key = "counter-selection"))]
pub selection: i64,

// The browser may read it, never write it.
#[livewire(locked)]
pub id: String,
