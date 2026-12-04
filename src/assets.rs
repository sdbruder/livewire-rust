//! The browser runtime an application serves: its bundle bytes, the tags that load them, and the
//! inline CSS they need.

use laravel::embed::Embedded;
use laravel::view::Html;

use crate::config::LivewireConfig;
use crate::frontend::Endpoints;

/// The built browser runtime, compiled into the binary so an application never runs Node.
static DIST: Embedded = laravel::embed!("dist");

/// The placeholder the style sheet carries until the configured progress-bar colour replaces it.
const PROGRESS_BAR_COLOR: &str = "__LIVEWIRE_PROGRESS_BAR_COLOR__";

/// The inline CSS `@livewireStyles` emits, as upstream writes it before minification.
const STYLES: &str = r#"<!-- Livewire Styles -->
<style >
    [wire\:loading][wire\:loading], [wire\:loading\.delay][wire\:loading\.delay], [wire\:loading\.list-item][wire\:loading\.list-item], [wire\:loading\.inline-block][wire\:loading\.inline-block], [wire\:loading\.inline][wire\:loading\.inline], [wire\:loading\.block][wire\:loading\.block], [wire\:loading\.flex][wire\:loading\.flex], [wire\:loading\.table][wire\:loading\.table], [wire\:loading\.grid][wire\:loading\.grid], [wire\:loading\.inline-flex][wire\:loading\.inline-flex] {
        display: none;
    }

    [wire\:loading\.delay\.none][wire\:loading\.delay\.none], [wire\:loading\.delay\.shortest][wire\:loading\.delay\.shortest], [wire\:loading\.delay\.shorter][wire\:loading\.delay\.shorter], [wire\:loading\.delay\.short][wire\:loading\.delay\.short], [wire\:loading\.delay\.default][wire\:loading\.delay\.default], [wire\:loading\.delay\.long][wire\:loading\.delay\.long], [wire\:loading\.delay\.longer][wire\:loading\.delay\.longer], [wire\:loading\.delay\.longest][wire\:loading\.delay\.longest] {
        display: none;
    }

    [wire\:offline][wire\:offline] {
        display: none;
    }

    [wire\:dirty]:not(textarea):not(input):not(select) {
        display: none;
    }

    :root {
        --livewire-progress-bar-color: __LIVEWIRE_PROGRESS_BAR_COLOR__;
    }

    [x-cloak="x-cloak"],
    [x-cloak=""] {
        display: none !important;
    }

    [wire\:cloak="wire:cloak"],
    [wire\:cloak=""] {
        display: none !important;
    }

    dialog#livewire-error::backdrop {
        background-color: rgba(0, 0, 0, .6);
    }
</style>"#;

/// The browser runtime an application serves: its bundle bytes, the tags that load them, and the
/// inline CSS they need.
#[derive(Debug, Clone)]
pub struct FrontendAssets {
    /// The frontend-related configuration.
    config: LivewireConfig,
    /// The paths the bundles are served under.
    endpoints: Endpoints,
}

impl FrontendAssets {
    /// The assets an application configured and the endpoints its routes registered.
    #[must_use]
    pub fn new(config: &LivewireConfig, endpoints: Endpoints) -> Self {
        Self {
            config: config.clone(),
            endpoints,
        }
    }

    /// The `@livewireStyles` markup: the exact inline `<style>` from upstream `styles()`.
    pub fn styles(&self) -> Html {
        let color = escape_html(&self.config.navigate.progress_bar_color);

        Html::raw(minify(&STYLES.replace(PROGRESS_BAR_COLOR, &color)))
    }

    /// The `@livewireScriptConfig` body: `window.livewireScriptConfig = {…};`
    #[must_use]
    pub fn script_config(&self, csrf: &str, nonce: Option<&str>) -> String {
        let mut entries = serde_json::Map::new();
        entries.insert("csrf".to_owned(), serde_json::Value::String(csrf.to_owned()));
        entries.insert("uri".to_owned(), serde_json::Value::String(self.update_uri()));
        entries.insert(
            "moduleUrl".to_owned(),
            serde_json::Value::String(self.endpoints.prefix().to_owned()),
        );
        entries.insert(
            "progressBar".to_owned(),
            serde_json::Value::String(self.progress_bar_attribute().to_owned()),
        );
        if let Some(nonce) = nonce {
            entries.insert("nonce".to_owned(), serde_json::Value::String(nonce.to_owned()));
        }

        let config = serde_json::Value::Object(entries);
        let nonce = nonce
            .map(|nonce| format!(" nonce=\"{}\"", escape_html(nonce)))
            .unwrap_or_default();

        format!("<script{nonce} data-navigate-once=\"true\">window.livewireScriptConfig = {config};</script>")
    }

    /// The `@livewireScripts` markup: the `<script>` tags, with `data-csrf`,
    /// `data-update-uri`, and `data-module-url`.
    pub fn scripts(&self, csrf: &str, nonce: Option<&str>, extra_attributes: &[(&str, &str)]) -> Html {
        let mut tag = String::with_capacity(256);
        tag.push_str("<script src=\"");
        tag.push_str(&escape_html(&self.script_url()));
        tag.push('"');

        if let Some(nonce) = nonce {
            tag.push_str(" nonce=\"");
            tag.push_str(&escape_html(nonce));
            tag.push('"');
        }

        let progress_bar = self.progress_bar_attribute();
        if !progress_bar.is_empty() {
            tag.push(' ');
            tag.push_str(progress_bar);
        }

        tag.push_str(" data-csrf=\"");
        tag.push_str(&escape_html(csrf));
        tag.push_str("\" data-module-url=\"");
        tag.push_str(&escape_html(self.endpoints.prefix()));
        tag.push_str("\" data-update-uri=\"");
        tag.push_str(&escape_html(&self.update_uri()));
        tag.push('"');

        for (name, value) in extra_attributes {
            tag.push(' ');
            tag.push_str(name);
            tag.push_str("=\"");
            tag.push_str(&escape_html(value));
            tag.push('"');
        }

        tag.push_str("></script>");

        Html::raw(tag)
    }

    /// The embedded bundle or source map by file name, such as `livewire.min.js`.
    #[must_use]
    pub fn bundle(&self, file: &str) -> Option<&'static [u8]> {
        DIST.get(file)
    }

    /// The asset id the query string carries, from `LIVEWIRE_ASSET_ID`.
    #[must_use]
    pub fn asset_id(&self) -> &'static str {
        env!("LIVEWIRE_ASSET_ID")
    }

    /// The complete URL of the script tag, with its cache-busting query string.
    fn script_url(&self) -> String {
        let mut url = match &self.config.asset_url {
            Some(asset_url) => asset_url.trim_end_matches('/').to_owned(),
            None => self.endpoints.script(true, self.config.csp_safe),
        };

        // A relative URL needs a leading slash; a URL with a scheme must keep its shape.
        if !url.contains("://") && !url.starts_with('/') {
            url.insert(0, '/');
        }

        let mut id = self.asset_id().to_owned();
        if self.config.csp_safe {
            id.push_str("-csp");
        }

        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str("id=");
        url.push_str(&id);

        url
    }

    /// The path or URL that receives component updates.
    fn update_uri(&self) -> String {
        self.config
            .update_uri
            .clone()
            .unwrap_or_else(|| self.endpoints.update())
    }

    /// The script tag attribute that suppresses the progress bar, or an empty string.
    fn progress_bar_attribute(&self) -> &'static str {
        if self.config.navigate.show_progress_bar {
            ""
        } else {
            "data-no-progress-bar"
        }
    }
}

/// Escape text for use in markup, as upstream's `escapeStringForHtml` does.
fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());

    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            _ => escaped.push(character),
        }
    }

    escaped
}

/// Remove tabs, vertical tabs, and runs of two or more whitespace characters, as upstream's
/// `minify()` does.
fn minify(subject: &str) -> String {
    let mut minified = String::with_capacity(subject.len());
    let mut whitespace = String::new();

    for character in subject.chars() {
        if character.is_whitespace() {
            whitespace.push(character);
            continue;
        }

        drain_whitespace(&mut whitespace, &mut minified);
        minified.push(character);
    }

    drain_whitespace(&mut whitespace, &mut minified);

    minified
}

/// Keep a lone whitespace character that upstream keeps, and drop the rest.
fn drain_whitespace(whitespace: &mut String, minified: &mut String) {
    let mut characters = whitespace.chars();
    if let (Some(only), None) = (characters.next(), characters.next())
        && only != '\t'
        && only != '\u{000B}'
    {
        minified.push(only);
    }

    whitespace.clear();
}

#[cfg(test)]
mod tests {
    use super::{FrontendAssets, minify};
    use crate::config::LivewireConfig;
    use crate::frontend::Endpoints;

    fn assets() -> FrontendAssets {
        FrontendAssets::new(&LivewireConfig::default(), Endpoints::new("base64:test-key"))
    }

    #[test]
    fn styles_are_the_upstream_minified_style_sheet() {
        let styles = assets().styles();
        let markup = styles.as_str();

        assert!(markup.starts_with("<!-- Livewire Styles -->\n<style >"));
        assert!(markup.ends_with("</style>"));
        assert!(markup.contains("--livewire-progress-bar-color: #2299dd;"));
        assert!(markup.contains("[wire\\:loading][wire\\:loading]"));
        assert!(markup.contains("[wire\\:dirty]:not(textarea):not(input):not(select) {display: none;}"));
        assert!(markup.contains("dialog#livewire-error::backdrop {background-color: rgba(0, 0, 0, .6);}"));
        assert!(!markup.contains('\t'));
        assert!(!markup.contains("  "));
        assert!(!markup.contains('\u{000B}'));
    }

    #[test]
    fn styles_use_the_configured_progress_bar_colour() {
        let mut config = LivewireConfig::default();
        config.navigate.progress_bar_color = "#ff0000".to_owned();

        let styles = FrontendAssets::new(&config, Endpoints::new("base64:test-key")).styles();

        assert!(styles.as_str().contains("--livewire-progress-bar-color: #ff0000;"));
        assert!(!styles.as_str().contains("#2299dd"));
    }

    #[test]
    fn minify_keeps_lone_whitespace_and_drops_runs() {
        assert_eq!(minify("a b"), "a b");
        assert_eq!(minify("a\nb"), "a\nb");
        assert_eq!(minify("a\n    b"), "ab");
        assert_eq!(minify("a\t b"), "ab");
        assert_eq!(minify("a   b"), "ab");
        assert_eq!(minify("a\u{000B}b"), "ab");
    }

    #[test]
    fn scripts_load_the_minified_bundle_with_the_asset_id() {
        let assets = assets();
        let markup = assets.scripts("csrf-token", None, &[]);
        let expected = format!(
            "<script src=\"{}/livewire.min.js?id={}\"",
            assets_id::prefix(),
            assets.asset_id()
        );

        assert!(markup.as_str().starts_with(&expected), "{markup}");
        assert!(markup.as_str().contains("data-csrf=\"csrf-token\""));
        assert!(
            markup
                .as_str()
                .contains(&format!("data-module-url=\"{}\"", assets_id::prefix()))
        );
        assert!(
            markup
                .as_str()
                .contains(&format!("data-update-uri=\"{}/update\"", assets_id::prefix()))
        );
        assert!(markup.as_str().ends_with("></script>"));
    }

    #[test]
    fn a_csp_build_loads_the_csp_bundle_and_busts_its_own_cache() {
        let config = LivewireConfig {
            csp_safe: true,
            ..LivewireConfig::default()
        };
        let assets = FrontendAssets::new(&config, Endpoints::new("base64:test-key"));

        let markup = assets.scripts("csrf-token", Some("nonce-value"), &[]);

        assert!(markup.as_str().contains("/livewire.csp.min.js?id="));
        assert!(markup.as_str().contains(&format!("{}-csp\"", assets.asset_id())));
        assert!(!markup.as_str().contains("/livewire.min.js?id="));
        assert!(markup.as_str().contains("nonce=\"nonce-value\""));
    }

    #[test]
    fn asset_url_replaces_the_endpoint_url() {
        let config = LivewireConfig {
            asset_url: Some("https://cdn.example.com/livewire.js".to_owned()),
            ..LivewireConfig::default()
        };
        let assets = FrontendAssets::new(&config, Endpoints::new("base64:test-key"));

        let markup = assets.scripts("csrf-token", None, &[]);

        assert!(markup.as_str().starts_with(&format!(
            "<script src=\"https://cdn.example.com/livewire.js?id={}\"",
            assets.asset_id()
        )));
    }

    #[test]
    fn a_relative_asset_url_gains_a_leading_slash() {
        let config = LivewireConfig {
            asset_url: Some("vendor/livewire.js".to_owned()),
            ..LivewireConfig::default()
        };
        let assets = FrontendAssets::new(&config, Endpoints::new("base64:test-key"));

        assert!(
            assets
                .scripts("csrf", None, &[])
                .as_str()
                .contains("src=\"/vendor/livewire.js?id=")
        );
    }

    #[test]
    fn an_asset_url_with_a_query_uses_an_ampersand() {
        let config = LivewireConfig {
            asset_url: Some("https://cdn.example.com/livewire.js?token=abc".to_owned()),
            ..LivewireConfig::default()
        };
        let assets = FrontendAssets::new(&config, Endpoints::new("base64:test-key"));

        assert!(
            assets
                .scripts("csrf", None, &[])
                .as_str()
                .contains("?token=abc&amp;id=")
        );
    }

    #[test]
    fn script_config_carries_every_value_the_runtime_reads() {
        let assets = assets();
        let config = assets.script_config("csrf-token", Some("nonce-value"));

        assert!(config.starts_with("<script nonce=\"nonce-value\" data-navigate-once=\"true\">"));
        assert!(config.contains("window.livewireScriptConfig = {"));
        assert!(config.contains("\"csrf\":\"csrf-token\""));
        assert!(config.contains(&format!("\"uri\":\"/livewire-{}/update\"", assets_id::hash())));
        assert!(config.contains(&format!("\"moduleUrl\":\"/livewire-{}\"", assets_id::hash())));
        assert!(config.contains("\"progressBar\":\"\""));
        assert!(config.contains("\"nonce\":\"nonce-value\""));
        assert!(config.ends_with(";</script>"));
    }

    #[test]
    fn script_config_omits_a_nonce_that_is_not_given() {
        let config = assets().script_config("csrf-token", None);

        assert!(!config.contains("nonce="));
        assert!(!config.contains("\"nonce\""));
    }

    #[test]
    fn script_config_uses_the_configured_update_uri() {
        let livewire = LivewireConfig {
            update_uri: Some("/custom/update".to_owned()),
            ..LivewireConfig::default()
        };
        let assets = FrontendAssets::new(&livewire, Endpoints::new("base64:test-key"));

        assert!(
            assets
                .script_config("csrf", None)
                .contains("\"uri\":\"/custom/update\"")
        );
        assert!(
            assets
                .scripts("csrf", None, &[])
                .as_str()
                .contains("data-update-uri=\"/custom/update\"")
        );
    }

    #[test]
    fn a_hidden_progress_bar_is_marked_in_both_tags() {
        let mut config = LivewireConfig::default();
        config.navigate.show_progress_bar = false;
        let assets = FrontendAssets::new(&config, Endpoints::new("base64:test-key"));

        assert!(
            assets
                .scripts("csrf", None, &[])
                .as_str()
                .contains(" data-no-progress-bar ")
        );
        assert!(
            assets
                .script_config("csrf", None)
                .contains("\"progressBar\":\"data-no-progress-bar\"")
        );
    }

    #[test]
    fn extra_script_attributes_are_escaped() {
        let markup = assets().scripts("csrf", None, &[("data-loaded", "a&b")]);

        assert!(markup.as_str().contains(" data-loaded=\"a&amp;b\""));
    }

    #[test]
    fn every_markup_value_is_escaped() {
        let markup = assets().scripts("<csrf>", Some("\"nonce\""), &[]);

        assert!(markup.as_str().contains("data-csrf=\"&lt;csrf&gt;\""));
        assert!(markup.as_str().contains("nonce=\"&quot;nonce&quot;\""));
    }

    #[test]
    fn bundles_are_the_embedded_files() {
        let assets = assets();

        assert!(
            !assets
                .bundle("livewire.min.js")
                .expect("livewire.min.js is embedded")
                .is_empty()
        );
        assert!(assets.bundle("livewire.csp.min.js").is_some());
        assert!(assets.bundle("../secret").is_none());
        assert!(assets.bundle("missing.js").is_none());
    }

    /// Helpers that read the endpoint paths out of an asset set.
    mod assets_id {
        use crate::frontend::Endpoints;

        pub fn hash() -> String {
            let prefix = Endpoints::new("base64:test-key");
            prefix.prefix().trim_start_matches("/livewire-").to_owned()
        }

        pub fn prefix() -> String {
            Endpoints::new("base64:test-key").prefix().to_owned()
        }
    }
}
