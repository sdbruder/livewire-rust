//! The JavaScript and CSS files a component ships beside its view.
//!
//! A component may ship `name.js`, `name.css`, and `name.global.css` next to its `.livewire` view (or
//! beside its Rust module when the view is inline). The routes serve them, and dehydrate announces
//! the ones that exist through `scriptModule`, `styleModule`, `globalStyleModule`, and
//! `childScriptModules`, as upstream does.

use std::path::PathBuf;

/// The files a component ships, by the hash the browser uses to bust their cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modules {
    /// The component's ES module.
    pub script: Option<u32>,
    /// The component's scoped stylesheet.
    pub style: Option<u32>,
    /// The component's global stylesheet.
    pub global_style: Option<u32>,
}

impl Modules {
    /// The modules `name` ships, hashed by their modification time.
    ///
    /// A missing request or an unreadable file contributes nothing, so a component without modules
    /// reports none.
    #[must_use]
    pub fn of(name: &str) -> Self {
        Self {
            script: file(name, "js").as_deref().and_then(hash),
            style: file(name, "css").as_deref().and_then(hash),
            global_style: file(name, "global.css").as_deref().and_then(hash),
        }
    }
}

/// The file a component's module lives in, in the first directory that holds one.
///
/// The name is normalized by the caller and split on its namespace and dot separators, so nothing
/// outside the configured roots can be reached.
#[must_use]
pub fn file(name: &str, extension: &str) -> Option<PathBuf> {
    use laravel_core::context::Internals as _;

    let context = laravel_core::context::Context::current()?;
    let base = context.config().app.base_path.clone();
    let config = crate::config::LivewireConfig::of(context.config());

    let find = |name: &str| -> Option<PathBuf> {
        let relative: PathBuf = name.split(['.', ':']).filter(|part| !part.is_empty()).collect();

        for root in [&config.view_path, &config.component_path] {
            let candidate = base.join(root).join(&relative).with_extension(extension);
            if candidate.is_file() {
                return Some(candidate);
            }
        }

        None
    };

    // The file sits beside the view, so an emoji-prefixed view has emoji-prefixed modules.
    find(name).or_else(|| crate::registry::emoji_variant(name).and_then(|variant| find(&variant)))
}

/// The hash upstream uses for a module: `crc32(filemtime)`, as a decimal string.
fn hash(path: &std::path::Path) -> Option<u32> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let seconds = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();

    Some(crate::session::crc32(seconds.to_string().as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::Modules;

    #[test]
    fn a_component_without_a_request_has_no_modules() {
        assert_eq!(Modules::of("missing"), Modules::default());
    }
}
