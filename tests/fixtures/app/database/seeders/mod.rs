use laravel::db::seeder;
use laravel::model::create;

use crate::models::{Post, User};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    let ada = create!(User::factory() {
        name: "Ada Lovelace",
        email: "ada@example.com",
    })
    .await?;

    let grace = create!(User::factory() {
        name: "Grace Hopper",
        email: "grace@example.com",
    })
    .await?;

    let posts = [
        (
            &ada,
            "Why this example exists",
            "Three pages, each one a step further: a static view, a single table query, and a query that reaches for a related table.",
        ),
        (
            &ada,
            "One table, one query",
            "The posts page reads every row from posts in a single query, newest first. No other table is touched.",
        ),
        (
            &grace,
            "Two tables, one eager load",
            "The post page loads the post and its author with one eager load: one query for the post, one for its user.",
        ),
        (
            &grace,
            "Server-rendered views",
            "Templates escape every value by default, and nothing is fetched until a handler asks for it.",
        ),
    ];

    for (user, title, body) in posts {
        create!(Post { user, title, body }).await?;
    }

    Ok(())
}
