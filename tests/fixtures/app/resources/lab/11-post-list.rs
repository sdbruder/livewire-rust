#[livewire(url(as = "page", use = "push", always_show = true))]
pub page: i64,

pub async fn next(&mut self) {
    self.go(self.page + 1).await;
}

async fn load(&mut self) -> Result<()> {
    let paginator = Post::query()
        .order_by(Post::id.desc())
        .paginate(PER_PAGE)
        .page(self.page as u64)
        .await?;

    self.posts = paginator.items().iter().map(Row::from).collect();
    Ok(())
}
