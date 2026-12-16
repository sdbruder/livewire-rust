//! Cache tags for computed properties.
//!
//! Laravel keys a tagged cache entry through its cache store; Laravel for Rust's cache has no
//! tagged stores. A tagged computed property therefore keys its entry by the current generation of
//! each tag, and [`flush_tags`] replaces a tag's generation so the next read computes again. The
//! old entry is left to expire with its own lifetime.

use std::fmt::Write as _;

use laravel::cache;
use laravel::time::Span;

/// How long a tag's generation outlives the entries keyed by it.
const TAG_TTL_SECONDS: i64 = 10 * 365 * 24 * 60 * 60;

/// The cache key of a computed property, including the current generation of each tag in `tags`.
///
/// Tags are sorted and de-duplicated, so the same set of tags always makes one key. With no tags
/// the key is `base` unchanged, as an untagged computed property stores it.
///
/// # Errors
///
/// Fails when the cache cannot be read.
pub async fn key(base: &str, tags: &[&str]) -> laravel::Result<String> {
    if tags.is_empty() {
        return Ok(base.to_owned());
    }

    let mut sorted: Vec<&str> = tags.to_vec();
    sorted.sort_unstable();
    sorted.dedup();

    let mut entries = Vec::with_capacity(sorted.len());
    for tag in sorted {
        let current = cache::get::<String>(&generation_key(tag))
            .await?
            .unwrap_or_else(|| "0".to_owned());
        entries.push((tag, current));
    }

    let entries: Vec<(&str, &str)> = entries
        .iter()
        .map(|(tag, generation)| (*tag, generation.as_str()))
        .collect();

    Ok(encode(base, &entries))
}

/// Replaces the generation of every tag in `tags`.
///
/// One tag in the list is enough to invalidate every cached computed property that carries it on
/// its next read.
///
/// # Errors
///
/// Fails when the cache cannot be written.
pub async fn flush_tags<I, S>(tags: I) -> laravel::Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let ttl = Span::new().seconds(TAG_TTL_SECONDS);

    for tag in tags {
        cache::put(&generation_key(tag.as_ref()), laravel::str::random(20), ttl).await?;
    }

    Ok(())
}

/// The cache key that holds a tag's current generation.
#[must_use]
pub fn generation_key(tag: &str) -> String {
    format!("lw_computed_tag.{tag}")
}

/// Joins `base` and each `(tag, generation)` pair without collisions for any tag text.
fn encode(base: &str, entries: &[(&str, &str)]) -> String {
    let mut key = String::with_capacity(base.len() + entries.len() * 32);
    key.push_str(base);
    key.push_str("#tags");

    for (tag, generation) in entries {
        let _ = write!(key, "/{}:{tag}/{}:{generation}", tag.len(), generation.len());
    }

    key
}

#[cfg(test)]
mod tests {
    use super::{encode, generation_key};

    #[test]
    fn a_tag_generation_has_its_own_key() {
        assert_eq!(generation_key("posts"), "lw_computed_tag.posts");
    }

    #[test]
    fn the_encoded_key_length_prefixes_tags_so_two_sets_cannot_collide() {
        let first = encode("lw_computed.counter.total", &[("a/b", "0")]);
        let second = encode("lw_computed.counter.total", &[("a", "b/2:0")]);

        assert_ne!(first, second);
        assert_eq!(first, "lw_computed.counter.total#tags/3:a/b/1:0");
    }
}
