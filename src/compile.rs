//! Turn a component's `.livewire` source into the Jinja template the engine renders.
//!
//! A component file is Blade-flavoured HTML: `<livewire:…>` tags, `@livewire`,
//! `@this`, `@entangle`, `@assets`, `@script`, `@teleport`, `@persist`,
//! `@island`, and the three asset helpers. This module rewrites exactly those
//! constructs and copies every other byte. Jinja tags (`{{ … }}`, `{% … %}`,
//! `{# … #}`) are left untouched, and an `@word` it does not know stays where
//! it is, so Blade control flow such as `@if` survives verbatim.
//!
//! Two framework transforms are injected on request:
//!
//! * Morph markers — `<!--[if BLOCK]><![endif]-->` before an opening
//!   `{% if %}`/`{% for %}` and `<!--[if ENDBLOCK]><![endif]-->` after its
//!   closing tag, matching `SupportMorphAwareBladeCompilation` byte for byte.
//!   A block inside an HTML tag (a conditional class, for example) gets none:
//!   the browser's morph would otherwise see a marker inside an attribute.
//! * Smart wire keys — a nested component with no `wire:key` receives a
//!   deterministic key built from the template identity, the component's
//!   position in the source, and each enclosing `loop.index0`.
//!
//! `@island … @endisland` compiles to the `<!--[if FRAGMENT:…]><![endif]-->`
//! marker pair that `js/fragment.js` and `js/island.js` parse, carrying `type`,
//! `name`, `token`, and `mode` as `key=value` pairs.
//!
//! Compilation never fails: truncated input, an unclosed tag, or an unbalanced
//! directive is copied as it stands.

/// Where a component's source came from, which keys its nested components deterministically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateIdentity {
    /// The component's name, such as `counter`.
    pub name: String,
    /// The view name or inline marker, such as `livewire.counter`.
    pub source: String,
}

impl TemplateIdentity {
    /// A stable, source-derived tag applied to this template's generated keys.
    fn hash(&self) -> String {
        let seed = if self.source.is_empty() {
            self.name.as_str()
        } else {
            self.source.as_str()
        };

        hash_text(seed)
    }
}

/// A stable FNV-1a tag for a string, used to identify a template or an inline view.
pub(crate) fn hash_text(value: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;

    for byte in value.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }

    format!("{hash:08x}")
}

/// What to inject while compiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompileOptions {
    /// Wrap conditionals, loops, and conditional class output in morph comments.
    pub inject_morph_markers: bool,
    /// Derive keys for nested components that have none.
    pub smart_wire_keys: bool,
}

/// One island block, compiled on its own so an update can render it without the component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Island {
    /// The name the browser sends, which is the token for an unnamed island.
    pub name: String,
    /// The token the fragment markers carry.
    pub token: String,
    /// Whether the island renders with every parent render.
    pub always: bool,
    /// Whether the island loads when it scrolls into view.
    pub lazy: bool,
    /// Whether the island loads after the page loads.
    pub defer: bool,
    /// Whether the island starts empty and renders only when triggered.
    pub skip: bool,
    /// The compiled body, without the outer fragment markers.
    pub source: String,
    /// The compiled placeholder body, when the source wrote `@placeholder`.
    pub placeholder: Option<String>,
    /// Values the directive sets in the island scope, as `(name, expression)` pairs.
    pub with: Vec<(String, String)>,
    /// The default update mode: `morph`, `append`, or `prepend`.
    pub mode: String,
}

/// A compiled template and the islands it contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compiled {
    /// The template the engine renders.
    pub template: String,
    /// The island bodies, in source order.
    pub islands: Vec<Island>,
    /// Source mistakes that stop the template from rendering.
    pub errors: Vec<String>,
}

/// Translates the component source into the Jinja the engine compiles.
pub fn compile(source: &str, identity: &TemplateIdentity, options: CompileOptions) -> String {
    compile_with_islands(source, identity, options).template
}

/// Translates the source and returns the islands it extracted along with the template.
///
/// The template keeps each island inline, behind a runtime choice of content, placeholder, or a
/// skip marker. The extracted body is what an island-only update renders.
#[must_use]
pub fn compile_with_islands(source: &str, identity: &TemplateIdentity, options: CompileOptions) -> Compiled {
    let mut compiler = Compiler::new(identity.hash(), options, loops_need_aliases(source));
    let template = compiler.translate(source, false);

    Compiled {
        template,
        islands: compiler.islands,
        errors: compiler.errors,
    }
}

/// The fragment pair the island client parses, around `html`.
#[must_use]
pub fn island_fragment(name: &str, token: &str, mode: &str, html: &str) -> String {
    let metadata = format!("type=island|name={name}|token={token}|mode={mode}");

    format!("<!--[if FRAGMENT:{metadata}]><![endif]-->{html}<!--[if ENDFRAGMENT:{metadata}]><![endif]-->")
}

/// The morph marker that opens a block for the browser's morph.
const BLOCK_START: &str = "<!--[if BLOCK]><![endif]-->";

/// The morph marker that closes a block for the browser's morph.
const BLOCK_END: &str = "<!--[if ENDBLOCK]><![endif]-->";

/// One compilation: counters, the loop stack, and the nested regions it recurses into.
struct Compiler {
    /// Whether any loop holds a keyed nested component, so loops need aliases.
    alias_loops: bool,
    /// Recursion guard for nested slots, islands, and attribute values.
    depth: usize,
    /// This template's stable hash, used in keys and island tokens.
    hash: String,
    /// How many islands have been emitted, which distinguishes their tokens.
    island_occurrence: usize,
    /// The islands extracted so far, in source order.
    islands: Vec<Island>,
    /// Source mistakes found while compiling.
    errors: Vec<String>,
    /// How many loops have been given an alias.
    loop_occurrence: usize,
    /// The aliases of the loops enclosing the current position, outermost first.
    loops: Vec<String>,
    /// How many nested components have been emitted, which keeps keys distinct.
    occurrence: usize,
    /// The injection options.
    options: CompileOptions,
    /// How many slots have been captured.
    slot_occurrence: usize,
}

impl Compiler {
    /// Prepare one compilation.
    fn new(hash: String, options: CompileOptions, alias_loops: bool) -> Self {
        Self {
            alias_loops,
            depth: 0,
            hash,
            island_occurrence: 0,
            islands: Vec::new(),
            errors: Vec::new(),
            loop_occurrence: 0,
            loops: Vec::new(),
            occurrence: 0,
            options,
            slot_occurrence: 0,
        }
    }

    /// Compile a piece of the template, `in_tag` telling whether it starts inside an HTML tag.
    fn translate(&mut self, text: &str, in_tag: bool) -> String {
        if self.depth > 64 {
            return text.to_string();
        }

        self.depth += 1;

        let result = self.translate_inner(text, in_tag);

        self.depth -= 1;

        result
    }

    /// The scanner proper: copies bytes, rewriting the directives it knows.
    fn translate_inner(&mut self, text: &str, start_in_tag: bool) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len() + 64);
        let mut index = 0;
        let mut in_tag = start_in_tag;
        let mut quote: Option<u8> = None;
        let mut raw_text: Option<String> = None;
        let mut pending_tag: Option<(String, bool)> = None;

        while index < bytes.len() {
            if let Some(active_quote) = quote {
                if bytes[index] == active_quote {
                    quote = None;
                    out.push(char::from(active_quote));
                    index += 1;
                    continue;
                }

                if bytes[index] == b'@' {
                    if let Some((consumed, replacement)) = self.directive(text, index) {
                        out.push_str(&replacement);
                        index += consumed;
                    } else {
                        out.push('@');
                        index += 1;
                    }
                    continue;
                }

                if bytes[index] == b'{' && starts_jinja(bytes, index) {
                    match jinja_end(text, index) {
                        Some(end) => {
                            out.push_str(&text[index..end]);
                            index = end;
                        }
                        None => {
                            out.push('{');
                            index += 1;
                        }
                    }
                    continue;
                }

                let start = index;
                index += 1;

                while index < bytes.len()
                    && bytes[index] != b'@'
                    && bytes[index] != b'{'
                    && bytes[index] != active_quote
                {
                    index += 1;
                }

                out.push_str(&text[start..index]);
                continue;
            }

            match bytes[index] {
                b'<' if !in_tag => {
                    if let Some(tag) = LivewireTag::parse(text, index) {
                        match tag.compile(self) {
                            Some(compiled) => {
                                out.push_str(&compiled);
                                index = tag.end;
                            }
                            None => {
                                out.push('<');
                                index += 1;
                            }
                        }
                        continue;
                    }

                    let mut cursor = index + 1;
                    let closing = cursor < bytes.len() && bytes[cursor] == b'/';

                    if closing {
                        cursor += 1;
                    }

                    let name_start = cursor;

                    while cursor < bytes.len() && bytes[cursor].is_ascii_alphanumeric() {
                        cursor += 1;
                    }

                    let opens_tag =
                        cursor > name_start || (cursor < bytes.len() && matches!(bytes[cursor], b'!' | b'?'));

                    if opens_tag {
                        in_tag = true;
                        pending_tag = if cursor > name_start {
                            Some((text[name_start..cursor].to_ascii_lowercase(), closing))
                        } else {
                            None
                        };
                    }

                    out.push('<');
                    index += 1;
                }
                b'>' if in_tag => {
                    in_tag = false;

                    if let Some((name, closing)) = pending_tag.take()
                        && (name == "script" || name == "style")
                    {
                        let self_closing = index > 0 && bytes[index - 1] == b'/';

                        if closing {
                            if raw_text.as_deref() == Some(name.as_str()) {
                                raw_text = None;
                            }
                        } else if !self_closing {
                            raw_text = Some(name);
                        }
                    }

                    out.push('>');
                    index += 1;
                }
                b'"' | b'\'' if in_tag => {
                    quote = Some(bytes[index]);
                    out.push(char::from(bytes[index]));
                    index += 1;
                }
                b'{' if starts_jinja(bytes, index) => match jinja_end(text, index) {
                    None => {
                        out.push('{');
                        index += 1;
                    }
                    Some(end) => {
                        let tag = &text[index..end];
                        let keyword = if bytes[index + 1] == b'%' {
                            jinja_keyword(tag)
                        } else {
                            ""
                        };
                        let markers = self.options.inject_morph_markers && !in_tag && raw_text.is_none();

                        if keyword == "raw" {
                            match text.get(end..).and_then(|rest| rest.find("{% endraw %}")) {
                                Some(offset) => {
                                    let stop = end + offset + "{% endraw %}".len();
                                    out.push_str(&text[index..stop]);
                                    index = stop;
                                }
                                None => {
                                    out.push_str(tag);
                                    index = end;
                                }
                            }
                        } else {
                            if keyword == "endfor" && !in_tag && !self.loops.is_empty() {
                                self.loops.pop();
                            }

                            if keyword == "for" && self.options.smart_wire_keys && self.alias_loops && !in_tag {
                                let alias = format!("lw_loop_{}", self.loop_occurrence);
                                self.loop_occurrence += 1;

                                if markers {
                                    out.push_str(BLOCK_START);
                                }

                                out.push_str(tag);
                                out.push_str("{% set ");
                                out.push_str(&alias);
                                out.push_str(" = loop %}");
                                self.loops.push(alias);
                            } else if (keyword == "if" || keyword == "for") && markers {
                                out.push_str(BLOCK_START);
                                out.push_str(tag);
                            } else if (keyword == "endif" || keyword == "endfor") && markers {
                                out.push_str(tag);
                                out.push_str(BLOCK_END);
                            } else {
                                out.push_str(tag);
                            }

                            index = end;
                        }
                    }
                },
                b'@' => match self.directive(text, index) {
                    Some((consumed, replacement)) => {
                        out.push_str(&replacement);
                        index += consumed;
                    }
                    None => {
                        out.push('@');
                        index += 1;
                    }
                },
                _ => {
                    let start = index;
                    index += 1;

                    while index < bytes.len() && !matches!(bytes[index], b'@' | b'<' | b'{' | b'"' | b'\'' | b'>') {
                        index += 1;
                    }

                    out.push_str(&text[start..index]);
                }
            }
        }

        out
    }

    /// Rewrite one `@directive` starting at `at`: what it consumed and what replaces it.
    fn directive(&mut self, text: &str, at: usize) -> Option<(usize, String)> {
        let bytes = text.as_bytes();

        if at > 0 && bytes[at - 1] == b'@' {
            return None;
        }

        let mut word_end = at + 1;

        if word_end >= bytes.len() || !(bytes[word_end].is_ascii_alphabetic() || bytes[word_end] == b'_') {
            return None;
        }

        word_end += 1;

        while word_end < bytes.len() && (bytes[word_end].is_ascii_alphanumeric() || bytes[word_end] == b'_') {
            word_end += 1;
        }

        let word = &text[at + 1..word_end];
        let mut cursor = word_end;

        while cursor < bytes.len() && (bytes[cursor] == b' ' || bytes[cursor] == b'\t') {
            cursor += 1;
        }

        let mut expression: Option<&str> = None;
        let mut after = word_end;

        if cursor < bytes.len() && bytes[cursor] == b'(' {
            let end = balanced_paren(text, cursor)?;
            expression = Some(&text[cursor + 1..end - 1]);
            after = end;
        }

        let word_consumed = word_end - at;

        match word {
            "this" => Some((word_consumed, "$wire".to_string())),
            "entangle" => {
                let value = expression?;
                let mut replacement = format!("$wire.entangle({})", value.trim());
                let mut consumed = after;

                for suffix in [".live", ".defer"] {
                    if text.get(after..).is_some_and(|rest| rest.starts_with(suffix)) {
                        replacement.push_str(suffix);
                        consumed += suffix.len();
                        break;
                    }
                }

                Some((consumed - at, replacement))
            }
            "livewire" => {
                let arguments = expression?;
                let replacement = self.livewire_expression(arguments)?;

                Some((after - at, replacement))
            }
            "assets" => Some((word_consumed, "{% livewire_assets %}".to_string())),
            "endassets" => Some((word_consumed, "{% endlivewire_assets %}".to_string())),
            "script" => Some((word_consumed, "{% livewire_script %}".to_string())),
            "endscript" => Some((word_consumed, "{% endlivewire_script %}".to_string())),
            "teleport" => {
                let selector = directive_value(expression);
                Some((after - at, format!("<template x-teleport=\"{selector}\">")))
            }
            "endteleport" => Some((word_consumed, "</template>".to_string())),
            "persist" => {
                let name = directive_value(expression);
                Some((after - at, format!("<div x-persist=\"{name}\">")))
            }
            "endpersist" => Some((word_consumed, "</div>".to_string())),
            "island" => self.island(text, at, expression, after),
            "livewireStyles" => Some((word_consumed, "{{ livewire_styles() }}".to_string())),
            "livewireScripts" => Some((word_consumed, "{{ livewire_scripts() }}".to_string())),
            "livewireScriptConfig" => Some((word_consumed, "{{ livewire_script_config() }}".to_string())),
            _ => None,
        }
    }

    /// Compile `@island … @endisland` into a runtime choice of content, placeholder, or skip.
    ///
    /// The island's body is also extracted, so an update can render it without the component.
    fn island(&mut self, text: &str, at: usize, expression: Option<&str>, after: usize) -> Option<(usize, String)> {
        let (end_at, end_after) = find_matching_endisland(text, after)?;
        let options = IslandOptions::parse(expression);

        let token = format!("{}-{}", self.hash, self.island_occurrence);
        self.island_occurrence += 1;

        let (marked, has_placeholder, placeholder_error) = mark_placeholders(&text[after..end_at]);

        if let Some(message) = placeholder_error {
            self.errors.push(message.to_owned());
        }

        let translated = self.translate(&marked, false);
        let body = strip_placeholder_spans(&translated);
        let placeholder = has_placeholder.then(|| placeholder_template(&translated));

        let mut with = Vec::new();

        if let Some(value) = &options.with {
            match parse_with(value) {
                Ok(entries) => with = entries,
                Err(message) => self.errors.push(message),
            }
        }

        let name = options.name.clone().unwrap_or_else(|| token.clone());
        let mode = options.mode.clone().unwrap_or_else(|| "morph".to_string());

        self.islands.push(Island {
            name,
            token: token.clone(),
            always: options.always,
            lazy: options.lazy,
            defer: options.defer,
            skip: options.skip,
            source: body,
            placeholder,
            with,
            mode,
        });

        // The engine renders the body separately with the component's data, so the island never
        // sees a variable declared outside it in the component template.
        Some((end_after - at, format!("{{{{ __lw_island_html('{token}') }}}}")))
    }

    /// Compile `@livewire(…)` into the same expression `<livewire:…>` produces.
    fn livewire_expression(&mut self, expression: &str) -> Option<String> {
        let arguments = split_top_level(expression, ',');
        let name = arguments.first()?.trim();

        if name.is_empty() {
            return None;
        }

        let occurrence = self.occurrence;
        self.occurrence += 1;

        let params = match arguments.get(1) {
            None => "{}".to_string(),
            Some(argument) => convert_params(argument.trim()),
        };

        let mut key: Option<String> = None;

        for argument in arguments.iter().skip(2) {
            let argument = argument.trim();

            if let Some(rest) = argument.strip_prefix("key:") {
                key = Some(rest.trim().to_string());
            } else if let Some(inner) = argument.strip_prefix("key(").and_then(|rest| rest.strip_suffix(')')) {
                key = Some(inner.trim().to_string());
            }
        }

        let key = key.unwrap_or_else(|| self.missing_key(occurrence));

        Some(format!("{{{{ livewire({name}, {params}, {key}) }}}}"))
    }

    /// The key argument for a component whose source declared none.
    fn missing_key(&self, occurrence: usize) -> String {
        if !self.options.smart_wire_keys {
            return "none".to_string();
        }

        let mut key = format!("'lw-{}-{}'", self.hash, occurrence);

        for alias in &self.loops {
            key.push_str(" ~ '-' ~ ");
            key.push_str(alias);
            key.push_str(".index0");
        }

        key
    }

    /// Compile an attribute value: direct text stays literal, echos become expressions.
    fn attribute_expression(&mut self, value: &str) -> String {
        if value.is_empty() {
            return "true".to_string();
        }

        let compiled = self.translate(value, true);

        if !compiled.contains("{{") {
            return jinja_string(&compiled);
        }

        interpolate(&compiled)
    }

    /// Compile a nested component into `{{ livewire(name, params, key) }}`.
    fn component_expression(&mut self, name: &str, attributes: &str, slot: Option<&str>) -> String {
        let occurrence = self.occurrence;
        self.occurrence += 1;

        let mut params: Vec<(String, String)> = Vec::new();
        let mut key: Option<String> = None;

        for (attribute, value) in parse_attributes(attributes) {
            match attribute.as_str() {
                "wire:key" | "key" => {
                    key = Some(match value {
                        Some(value) => self.attribute_expression(&value),
                        None => "none".to_string(),
                    });
                    continue;
                }
                _ => {}
            }

            if let Some(bound) = attribute.strip_prefix(':') {
                let value = match value {
                    None => "true".to_string(),
                    Some(value) => {
                        let trimmed = value.trim();

                        match strip_braces(trimmed) {
                            Some(inner) => inner.trim().to_string(),
                            None => trimmed.to_string(),
                        }
                    }
                };

                params.push((bound.to_string(), value));
            } else {
                let value = match value {
                    Some(value) => self.attribute_expression(&value),
                    None => "true".to_string(),
                };

                params.push((attribute, value));
            }
        }

        if let Some(slot) = slot {
            params.push(("slot".to_string(), slot.to_string()));
        }

        let key = key.unwrap_or_else(|| self.missing_key(occurrence));

        let mut expression = String::from("{{ livewire(");
        expression.push_str(&jinja_string(name));
        expression.push_str(", {");

        for (index, (name, value)) in params.iter().enumerate() {
            if index > 0 {
                expression.push_str(", ");
            }

            expression.push_str(&jinja_string(name));
            expression.push_str(": ");
            expression.push_str(value);
        }

        expression.push_str("}, ");
        expression.push_str(&key);
        expression.push_str(") }}");

        expression
    }
}

/// A `<livewire:…>` tag found in the source.
struct LivewireTag<'a> {
    /// The attributes between the name and the closing bracket.
    attributes: &'a str,
    /// Where the tag ends, which for a paired tag is past its closing tag.
    end: usize,
    /// The slot content of a paired tag.
    inner: Option<&'a str>,
    /// The component name, without the `livewire:` prefix.
    name: &'a str,
    /// Whether the tag closed on itself.
    self_closing: bool,
}

impl<'a> LivewireTag<'a> {
    /// Parse a tag at `at`, or nothing when this is not a well-formed Livewire tag.
    fn parse(text: &'a str, at: usize) -> Option<Self> {
        let bounds = livewire_tag_bounds(text, at)?;

        if bounds.self_closing {
            return Some(Self {
                attributes: &text[bounds.name_end..bounds.attributes_end],
                end: bounds.tag_end,
                inner: None,
                name: &text[bounds.name_start..bounds.name_end],
                self_closing: true,
            });
        }

        let name = &text[bounds.name_start..bounds.name_end];
        let closing = format!("</livewire:{name}>");
        let close_offset = text.get(bounds.tag_end..)?.find(&closing)?;
        let close_start = bounds.tag_end + close_offset;
        let end = close_start + closing.len();

        Some(Self {
            attributes: &text[bounds.name_end..bounds.attributes_end],
            end,
            inner: Some(&text[bounds.tag_end..close_start]),
            name,
            self_closing: false,
        })
    }

    /// Compile this tag, or nothing when it should stay as written.
    fn compile(&self, compiler: &mut Compiler) -> Option<String> {
        match self.name {
            "styles" => return Some("{{ livewire_styles() }}".to_string()),
            "scripts" => return Some("{{ livewire_scripts() }}".to_string()),
            _ => {}
        }

        if self.self_closing {
            return Some(compiler.component_expression(self.name, self.attributes, None));
        }

        let inner = self.inner?;
        let inner = compiler.translate(inner, false);

        let variable = format!("lw_slot_{}", compiler.slot_occurrence);
        compiler.slot_occurrence += 1;

        let expression = compiler.component_expression(self.name, self.attributes, Some(&variable));

        Some(format!("{{% set {variable} %}}{inner}{{% endset %}}{expression}"))
    }
}

/// Where a `<livewire:name …>` tag starts and ends in the source.
struct TagBounds {
    /// The byte just past the closing `>`.
    attributes_end: usize,
    /// The byte where the name ends.
    name_end: usize,
    /// The byte where the component name starts.
    name_start: usize,
    /// Whether the tag closed on itself.
    self_closing: bool,
    /// The byte just past the whole tag.
    tag_end: usize,
}

/// Find the bounds of a `<livewire:name …>` tag at `at`.
fn livewire_tag_bounds(text: &str, at: usize) -> Option<TagBounds> {
    let prefix = "<livewire:";

    if !text.get(at..)?.starts_with(prefix) {
        return None;
    }

    let bytes = text.as_bytes();
    let mut cursor = at + prefix.len();
    let name_start = cursor;

    while cursor < bytes.len()
        && (bytes[cursor].is_ascii_alphanumeric() || matches!(bytes[cursor], b'_' | b'.' | b'-' | b':'))
    {
        cursor += 1;
    }

    if cursor == name_start {
        return None;
    }

    let name_end = cursor;
    let mut quote: Option<u8> = None;

    while cursor < bytes.len() {
        let byte = bytes[cursor];

        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
            cursor += 1;
            continue;
        }

        match byte {
            b'"' | b'\'' => quote = Some(byte),
            b'>' => {
                let self_closing = cursor > name_end && bytes[cursor - 1] == b'/';
                let attributes_end = if self_closing { cursor - 1 } else { cursor };

                return Some(TagBounds {
                    attributes_end,
                    name_end,
                    name_start,
                    self_closing,
                    tag_end: cursor + 1,
                });
            }
            _ => {}
        }

        cursor += 1;
    }

    None
}

/// Whether the attributes of a tag carry an explicit key.
fn attributes_have_key(attributes: &str) -> bool {
    parse_attributes(attributes)
        .iter()
        .any(|(name, _)| name == "wire:key" || name == "key")
}

/// Parse a tag's attributes into their names and values.
fn parse_attributes(attributes: &str) -> Vec<(String, Option<String>)> {
    let bytes = attributes.as_bytes();
    let mut parsed = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        if index >= bytes.len() {
            break;
        }

        if bytes[index] == b'/' {
            index += 1;
            continue;
        }

        let name_start = index;

        while index < bytes.len() && !bytes[index].is_ascii_whitespace() && !matches!(bytes[index], b'=' | b'/' | b'>')
        {
            index += 1;
        }

        if index == name_start {
            index += 1;
            continue;
        }

        let name = attributes[name_start..index].to_string();

        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        let mut value = None;

        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;

            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }

            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let start = index;

                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }

                value = Some(attributes[start..index].to_string());

                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let start = index;

                while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }

                value = Some(attributes[start..index].to_string());
            }
        }

        parsed.push((name, value));
    }

    parsed
}

/// The options `@island(…)` accepts at compile time.
struct IslandOptions {
    /// Render the island with every parent render.
    always: bool,
    /// Defer the island until the browser reaches it.
    defer: bool,
    /// Load the island when it scrolls into view.
    lazy: bool,
    /// The update mode, which is `morph` unless the source says `append` or `prepend`.
    mode: Option<String>,
    /// The island's name, used by `wire:island`.
    name: Option<String>,
    /// Start empty and render only when triggered.
    skip: bool,
    /// Values that override the island's scope, as a Jinja map expression.
    with: Option<String>,
}

impl IslandOptions {
    /// Read the directive's named arguments.
    fn parse(expression: Option<&str>) -> Self {
        let mut options = Self {
            always: false,
            defer: false,
            lazy: false,
            mode: None,
            name: None,
            skip: false,
            with: None,
        };

        if let Some(expression) = expression {
            for part in split_top_level(expression, ',') {
                let Some((key, value)) = part.split_once(':') else {
                    continue;
                };

                let key = key.trim();
                let value = value.trim();

                match key {
                    "name" => options.name = Some(unquote(value).unwrap_or(value).to_string()),
                    "mode" => options.mode = Some(unquote(value).unwrap_or(value).to_string()),
                    "lazy" => options.lazy = value == "true",
                    "defer" => options.defer = value == "true",
                    "always" => options.always = value == "true",
                    "skip" => options.skip = value == "true",
                    "with" => options.with = Some(value.to_owned()),
                    _ => {}
                }
            }
        }

        options
    }
}

/// Find the `@endisland` matching an `@island` that ends at `from`.
fn find_matching_endisland(text: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut index = from;
    let mut depth = 0usize;

    while index < bytes.len() {
        if bytes[index] == b'{' && starts_jinja(bytes, index) {
            index = jinja_end(text, index)?;
            continue;
        }

        if bytes[index] == b'@' {
            let mut word_end = index + 1;

            while word_end < bytes.len() && (bytes[word_end].is_ascii_alphanumeric() || bytes[word_end] == b'_') {
                word_end += 1;
            }

            match &text[index + 1..word_end] {
                "island" => {
                    depth += 1;
                    index = word_end;
                    continue;
                }
                "endisland" if depth == 0 => return Some((index, word_end)),
                "endisland" => {
                    depth -= 1;
                    index = word_end;
                    continue;
                }
                _ => {}
            }

            index = word_end;
            continue;
        }

        index += 1;
    }

    None
}

/// Private-use sentinels that carry `@placeholder` boundaries through translation.
const PLACEHOLDER_START: &str = "\u{1f}livewire:placeholder:start\u{1f}";
const PLACEHOLDER_END: &str = "\u{1f}livewire:placeholder:end\u{1f}";

/// Marks every `@placeholder … @endplaceholder` block with sentinels before translation.
///
/// A placeholder may sit inside a Jinja control block, so it is not extracted at compile time;
/// the marked body translates once, and the sentinels split the normal body from the
/// placeholder-mode template. A placeholder inside a nested island belongs to that island.
fn mark_placeholders(text: &str) -> (String, bool, Option<&'static str>) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    let mut island_depth = 0usize;
    let mut found = false;

    while index < bytes.len() {
        if bytes[index] == b'{' && starts_jinja(bytes, index) {
            index = jinja_end(text, index).unwrap_or(bytes.len());
            continue;
        }

        if bytes[index] == b'@' {
            let word_start = index + 1;
            let mut word_end = word_start;

            while word_end < bytes.len() && (bytes[word_end].is_ascii_alphanumeric() || bytes[word_end] == b'_') {
                word_end += 1;
            }

            match &text[word_start..word_end] {
                "island" => {
                    island_depth += 1;
                    index = word_end;
                    continue;
                }
                "endisland" => {
                    island_depth = island_depth.saturating_sub(1);
                    index = word_end;
                    continue;
                }
                "placeholder" if island_depth == 0 => {
                    let content_start = skip_arguments(text, word_end);
                    let Some((end_start, end_after)) = find_endplaceholder(text, content_start) else {
                        return (
                            text.to_owned(),
                            false,
                            Some("`@placeholder` is missing its `@endplaceholder`"),
                        );
                    };

                    out.push_str(&text[copied..index]);
                    out.push_str(PLACEHOLDER_START);
                    out.push_str(&text[content_start..end_start]);
                    out.push_str(PLACEHOLDER_END);
                    copied = end_after;
                    index = end_after;
                    found = true;
                    continue;
                }
                _ => {}
            }

            index = word_end;
            continue;
        }

        index += 1;
    }

    if found {
        out.push_str(&text[copied..]);
        (out, true, None)
    } else {
        (text.to_owned(), false, None)
    }
}

/// Finds the `@endplaceholder` that closes a placeholder opened at `from`.
fn find_endplaceholder(text: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut index = from;
    let mut island_depth = 0usize;

    while index < bytes.len() {
        if bytes[index] == b'{' && starts_jinja(bytes, index) {
            index = jinja_end(text, index).unwrap_or(bytes.len());
            continue;
        }

        if bytes[index] == b'@' {
            let mut end = index + 1;

            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
                end += 1;
            }

            match &text[index + 1..end] {
                "island" => island_depth += 1,
                "endisland" => island_depth = island_depth.saturating_sub(1),
                "endplaceholder" if island_depth == 0 => return Some((index, end)),
                _ => {}
            }

            index = end;
            continue;
        }

        index += 1;
    }

    None
}

/// Removes every placeholder block from a translated island body.
fn strip_placeholder_spans(text: &str) -> String {
    if !text.contains(PLACEHOLDER_START) {
        return text.to_owned();
    }

    let mut body = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find(PLACEHOLDER_START) {
        body.push_str(&rest[..start]);
        let after = &rest[start + PLACEHOLDER_START.len()..];

        if let Some(end) = after.find(PLACEHOLDER_END) {
            rest = &after[end + PLACEHOLDER_END.len()..];
        } else {
            rest = after;
        }
    }

    body.push_str(rest);
    body
}

/// Builds the placeholder-mode template: every output is guarded by `__lw_placeholder_done()`
/// and `@endplaceholder` marks completion, so a placeholder reached inside a conditional stops
/// the rest of the body as upstream's `return` does.
fn placeholder_template(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 128);
    let mut rest = text;

    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(PLACEHOLDER_START) {
            rest = after;
            continue;
        }

        if let Some(after) = rest.strip_prefix(PLACEHOLDER_END) {
            out.push_str("{{ __lw_placeholder_stop() }}");
            rest = after;
            continue;
        }

        if rest.starts_with("<!--[if ")
            && let Some(end) = rest.find("><![endif]-->")
        {
            let stop = end + "><![endif]-->".len();
            out.push_str(&rest[..stop]);
            rest = &rest[stop..];
            continue;
        }

        if rest.starts_with("{#")
            && let Some(end) = rest[2..].find("#}")
        {
            let stop = 2 + end + 2;
            out.push_str(&rest[..stop]);
            rest = &rest[stop..];
            continue;
        }

        if rest.starts_with("{{")
            && let Some(end) = rest[2..].find("}}")
        {
            let stop = 2 + end + 2;
            push_placeholder_guard(&mut out, &rest[..stop]);
            rest = &rest[stop..];
            continue;
        }

        if rest.starts_with("{%")
            && let Some(end) = rest[2..].find("%}")
        {
            let stop = 2 + end + 2;
            let tag = &rest[..stop];
            let name = jinja_tag_name(&rest[2..2 + end]);

            if name == "raw"
                && let Some(offset) = rest[stop..].find("{% endraw %}")
            {
                let raw_stop = stop + offset + "{% endraw %}".len();
                push_placeholder_guard(&mut out, &rest[..raw_stop]);
                rest = &rest[raw_stop..];
                continue;
            }

            if is_placeholder_control_tag(name) {
                out.push_str(tag);
            } else {
                push_placeholder_guard(&mut out, tag);
            }
            rest = &rest[stop..];
            continue;
        }

        let next = ["{{", "{%", "{#", "<!--[if ", PLACEHOLDER_START, PLACEHOLDER_END]
            .iter()
            .filter_map(|marker| rest.find(marker))
            .filter(|offset| *offset > 0)
            .min()
            .unwrap_or(rest.len());

        push_placeholder_guard(&mut out, &rest[..next]);
        rest = &rest[next..];
    }

    out
}

/// Guards one output chunk so it renders only before the placeholder was reached.
fn push_placeholder_guard(out: &mut String, chunk: &str) {
    if chunk.is_empty() {
        return;
    }

    out.push_str("{% if not __lw_placeholder_done() %}");
    out.push_str(chunk);
    out.push_str("{% endif %}");
}

/// The name of a Jinja tag, such as `if` from `{% if count %}`.
fn jinja_tag_name(inner: &str) -> &str {
    let trimmed = inner.trim_start().trim_start_matches(['-', '+']).trim_start();
    let end = trimmed
        .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .unwrap_or(trimmed.len());

    &trimmed[..end]
}

/// Tags that structure the template rather than emit output on their own.
fn is_placeholder_control_tag(name: &str) -> bool {
    matches!(
        name,
        "if" | "elif"
            | "else"
            | "endif"
            | "for"
            | "endfor"
            | "block"
            | "endblock"
            | "extends"
            | "import"
            | "from"
            | "macro"
            | "endmacro"
            | "call"
            | "endcall"
            | "filter"
            | "endfilter"
            | "set"
            | "endset"
            | "with"
            | "endwith"
            | "autoescape"
            | "endautoescape"
            | "raw"
            | "endraw"
            | "break"
            | "continue"
    )
}

/// Read an island's `with:` map literal into `(name, expression)` pairs.
fn parse_with(value: &str) -> Result<Vec<(String, String)>, String> {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('{')
        .and_then(|value| value.strip_suffix('}'))
        .ok_or_else(|| "island `with:` needs a map literal, such as `with: {'label': label}`".to_owned())?;

    let mut entries = Vec::new();

    for part in split_top_level(inner, ',') {
        let part = part.trim();

        if part.is_empty() {
            continue;
        }

        let Some(at) = find_top_level(part, ":") else {
            return Err(format!("island `with:` entry `{part}` has no value"));
        };

        let key = part[..at].trim();
        let key = unquote(key).ok_or_else(|| format!("island `with:` key `{key}` must be a string"))?;

        if !is_identifier(key) {
            return Err(format!("island `with:` key `{key}` is not a variable name"));
        }

        entries.push((key.to_owned(), part[at + 1..].trim().to_owned()));
    }

    Ok(entries)
}

/// Whether `key` is a plain variable name.
fn is_identifier(key: &str) -> bool {
    let mut characters = key.chars();

    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters.all(|character| character.is_alphanumeric() || character == '_')
}

/// Skip whitespace and an optional balanced argument list after a directive word.
fn skip_arguments(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let mut index = from;

    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }

    if index >= bytes.len() || bytes[index] != b'(' {
        return from;
    }

    let mut depth = 0usize;

    while index < bytes.len() {
        match bytes[index] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;

                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }

        index += 1;
    }

    from
}

/// Whether any loop holds a nested component that needs a generated key.
fn loops_need_aliases(source: &str) -> bool {
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut depth = 0usize;

    while index < bytes.len() {
        if bytes[index] == b'{'
            && starts_jinja(bytes, index)
            && let Some(end) = jinja_end(source, index)
        {
            let keyword = if bytes[index + 1] == b'%' {
                jinja_keyword(&source[index..end])
            } else {
                ""
            };

            match keyword {
                "for" => depth += 1,
                "endfor" => depth = depth.saturating_sub(1),
                "raw" => {
                    if let Some(offset) = source.get(end..).and_then(|rest| rest.find("{% endraw %}")) {
                        index = end + offset + "{% endraw %}".len();
                        continue;
                    }
                }
                _ => {}
            }

            index = end;
            continue;
        }

        if bytes[index] == b'<'
            && let Some(bounds) = livewire_tag_bounds(source, index)
        {
            if depth > 0 && !attributes_have_key(&source[bounds.name_end..bounds.attributes_end]) {
                return true;
            }

            index = bounds.tag_end;
            continue;
        }

        if bytes[index] == b'@'
            && source[index..].starts_with("@livewire")
            && bytes
                .get(index + "@livewire".len())
                .is_none_or(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
        {
            let mut cursor = index + "@livewire".len();

            while bytes.get(cursor).is_some_and(|byte| byte.is_ascii_whitespace()) {
                cursor += 1;
            }

            if bytes.get(cursor) == Some(&b'(')
                && let Some(end) = balanced_paren(source, cursor)
            {
                let expression = &source[cursor + 1..end - 1];
                let arguments = split_top_level(expression, ',');
                let keyed = arguments.iter().skip(2).any(|argument| {
                    let argument = argument.trim();
                    argument.starts_with("key:") || (argument.starts_with("key(") && argument.ends_with(')'))
                });

                if depth > 0 && !keyed {
                    return true;
                }

                index = end;
                continue;
            }
        }

        index += 1;
    }

    false
}

/// Insert an island lazy-loading attribute into the first element of `html`.
pub(crate) fn inject_island_attribute(html: &str, attribute: &str) -> String {
    let bytes = html.as_bytes();
    let mut index = 0;

    while index + 1 < bytes.len() {
        if bytes[index] == b'<' && bytes[index + 1].is_ascii_alphabetic() {
            let mut cursor = index + 2;

            while cursor < bytes.len() && (bytes[cursor].is_ascii_alphanumeric() || bytes[cursor] == b'-') {
                cursor += 1;
            }

            let mut out = String::with_capacity(html.len() + attribute.len() + 1);
            out.push_str(&html[..cursor]);
            out.push(' ');
            out.push_str(attribute);
            out.push_str(&html[cursor..]);

            return out;
        }

        index += 1;
    }

    format!("<span {attribute}>{html}</span>")
}

/// Turn a directive's expression into an attribute value.
fn directive_value(expression: Option<&str>) -> String {
    match expression {
        None => String::new(),
        Some(expression) => {
            let trimmed = expression.trim();

            if let Some(inner) = unquote(trimmed) {
                escape_attribute(inner)
            } else if trimmed.starts_with("{{") {
                trimmed.to_string()
            } else {
                format!("{{{{ {trimmed} }}}}")
            }
        }
    }
}

/// Escape a value for a double-quoted HTML attribute.
fn escape_attribute(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// Convert a component's `params` argument into a Jinja map.
fn convert_params(value: &str) -> String {
    if value.is_empty() {
        return "{}".to_string();
    }

    if value.starts_with('[') && value.ends_with(']') {
        return convert_php_array(&value[1..value.len() - 1]);
    }

    if value.starts_with('{') && value.ends_with('}') {
        return convert_object(&value[1..value.len() - 1]);
    }

    if let Some(inner) = value.strip_prefix("array(").and_then(|rest| rest.strip_suffix(')')) {
        return convert_php_array(inner);
    }

    value.to_string()
}

/// Convert the body of a PHP array literal into a Jinja map or list.
fn convert_php_array(inner: &str) -> String {
    let mut pairs: Vec<(Option<String>, String)> = Vec::new();

    for entry in split_top_level(inner, ',') {
        let entry = entry.trim();

        if entry.is_empty() {
            continue;
        }

        if let Some(position) = find_top_level(entry, "=>") {
            let key = entry[..position].trim();
            let value = entry[position + 2..].trim();

            pairs.push((Some(unquote(key).unwrap_or(key).to_string()), convert_value(value)));
        } else {
            pairs.push((None, convert_value(entry)));
        }
    }

    if pairs.is_empty() {
        return "{}".to_string();
    }

    if pairs.iter().any(|(key, _)| key.is_some()) {
        let mut out = String::from("{");

        for (index, (key, value)) in pairs.iter().enumerate() {
            if index > 0 {
                out.push_str(", ");
            }

            let key = key.clone().unwrap_or_else(|| index.to_string());
            out.push_str(&jinja_string(&key));
            out.push_str(": ");
            out.push_str(value);
        }

        out.push('}');

        return out;
    }

    let values: Vec<String> = pairs.into_iter().map(|(_, value)| value).collect();

    format!("[{}]", values.join(", "))
}

/// Convert the body of a JSON-style object into a Jinja map.
fn convert_object(inner: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();

    for entry in split_top_level(inner, ',') {
        let entry = entry.trim();

        if entry.is_empty() {
            continue;
        }

        let Some(position) = find_top_level(entry, ":") else {
            return format!("{{{inner}}}");
        };

        let key = entry[..position].trim();
        let value = entry[position + 1..].trim();

        pairs.push((unquote(key).unwrap_or(key).to_string(), convert_value(value)));
    }

    let mut out = String::from("{");

    for (index, (key, value)) in pairs.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }

        out.push_str(&jinja_string(key));
        out.push_str(": ");
        out.push_str(value);
    }

    out.push('}');

    out
}

/// Convert one value inside a literal: nested array literals become Jinja collections.
fn convert_value(value: &str) -> String {
    let trimmed = value.trim();

    if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
        return convert_php_array(&trimmed[1..trimmed.len() - 1]);
    }

    if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() >= 2 {
        return convert_object(&trimmed[1..trimmed.len() - 1]);
    }

    if let Some(inner) = trimmed.strip_prefix("array(").and_then(|rest| rest.strip_suffix(')')) {
        return convert_php_array(inner);
    }

    trimmed.to_string()
}

/// Turn compiled attribute text into a Jinja expression, echos becoming values.
fn interpolate(compiled: &str) -> String {
    let bytes = compiled.as_bytes();
    let mut parts: Vec<(bool, &str)> = Vec::new();
    let mut index = 0;
    let mut literal_start = 0;

    while index + 1 < bytes.len() {
        if bytes[index] == b'{'
            && bytes[index + 1] == b'{'
            && let Some(end) = jinja_end(compiled, index)
        {
            if index > literal_start {
                parts.push((false, &compiled[literal_start..index]));
            }

            parts.push((true, &compiled[index + 2..end - 2]));
            index = end;
            literal_start = end;
            continue;
        }

        index += 1;
    }

    if literal_start < compiled.len() {
        parts.push((false, &compiled[literal_start..]));
    }

    match parts.as_slice() {
        [] => "''".to_string(),
        [(true, expression)] => expression.trim().to_string(),
        [(false, literal)] => jinja_string(literal),
        _ => {
            let mut out = String::new();

            for (index, (is_expression, part)) in parts.iter().enumerate() {
                if index > 0 {
                    out.push_str(" ~ ");
                }

                if *is_expression {
                    out.push('(');
                    out.push_str(part.trim());
                    out.push(')');
                } else if part.is_empty() {
                    out.push_str("''");
                } else {
                    out.push_str(&jinja_string(part));
                }
            }

            out
        }
    }
}

/// Quote `value` as a Jinja string literal.
fn jinja_string(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');

    for character in value.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '\'' => quoted.push_str("\\'"),
            other => quoted.push(other),
        }
    }

    quoted.push('\'');

    quoted
}

/// Strip matching single or double quotes from `value`.
fn unquote(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();

    if bytes.len() < 2 {
        return None;
    }

    let first = bytes[0];
    let last = bytes[bytes.len() - 1];

    if first != last || !matches!(first, b'"' | b'\'') {
        return None;
    }

    Some(&value[1..value.len() - 1])
}

/// Strip `{{ }}` from a value that is exactly one echo.
fn strip_braces(value: &str) -> Option<&str> {
    value.strip_prefix("{{")?.strip_suffix("}}")
}

/// Whether a Jinja tag starts at `index`.
fn starts_jinja(bytes: &[u8], index: usize) -> bool {
    index + 1 < bytes.len() && matches!(bytes[index + 1], b'{' | b'%' | b'#')
}

/// The byte just past the Jinja tag starting at `start`.
fn jinja_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let closer: &[u8] = match bytes.get(start + 1) {
        Some(b'{') => b"}}",
        Some(b'%') => b"%}",
        Some(b'#') => b"#}",
        _ => return None,
    };

    let mut index = start + 2;
    let mut quote: Option<u8> = None;

    while index < bytes.len() {
        if let Some(active) = quote {
            if bytes[index] == b'\\' {
                index = (index + 2).min(bytes.len());
                continue;
            }

            if bytes[index] == active {
                quote = None;
            }

            index += 1;
            continue;
        }

        match bytes[index] {
            b'"' | b'\'' => quote = Some(bytes[index]),
            _ => {
                if bytes[index..].starts_with(closer) {
                    return Some(index + closer.len());
                }
            }
        }

        index += 1;
    }

    None
}

/// The keyword a `{% … %}` tag starts with, `-` whitespace control included.
fn jinja_keyword(tag: &str) -> &str {
    let inner = tag.strip_prefix("{%").unwrap_or(tag);
    let inner = inner.strip_suffix("%}").unwrap_or(inner);
    let inner = inner.trim().trim_start_matches('-').trim_start();

    let end = inner
        .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .unwrap_or(inner.len());

    &inner[..end]
}

/// The byte just past the `)` matching the `(` at `open`.
fn balanced_paren(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = open;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;

    while index < bytes.len() {
        if let Some(active) = quote {
            if bytes[index] == b'\\' {
                index = (index + 2).min(bytes.len());
                continue;
            }

            if bytes[index] == active {
                quote = None;
            }

            index += 1;
            continue;
        }

        match bytes[index] {
            b'"' | b'\'' => quote = Some(bytes[index]),
            b'(' => depth += 1,
            b')' => {
                depth -= 1;

                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }

        index += 1;
    }

    None
}

/// Split `value` on `separator` where it is not inside quotes, brackets, or braces.
fn split_top_level(value: &str, separator: char) -> Vec<&str> {
    let bytes = value.as_bytes();
    let separator = separator as u8;
    let mut parts = Vec::new();
    let mut start = 0;
    let mut index = 0;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;

    while index < bytes.len() {
        if let Some(active) = quote {
            if bytes[index] == b'\\' {
                index = (index + 2).min(bytes.len());
                continue;
            }

            if bytes[index] == active {
                quote = None;
            }

            index += 1;
            continue;
        }

        match bytes[index] {
            b'"' | b'\'' => quote = Some(bytes[index]),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            byte if byte == separator && depth == 0 => {
                parts.push(&value[start..index]);
                start = index + 1;
            }
            _ => {}
        }

        index += 1;
    }

    parts.push(&value[start..]);

    parts
}

/// Find `needle` in `value` where it is not inside quotes, brackets, or braces.
fn find_top_level(value: &str, needle: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut index = 0;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;

    while index < bytes.len() {
        if let Some(active) = quote {
            if bytes[index] == b'\\' {
                index = (index + 2).min(bytes.len());
                continue;
            }

            if bytes[index] == active {
                quote = None;
            }

            index += 1;
            continue;
        }

        match bytes[index] {
            b'"' | b'\'' => quote = Some(bytes[index]),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {
                if depth == 0 && value[index..].starts_with(needle) {
                    return Some(index);
                }
            }
        }

        index += 1;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_OPTIONS: CompileOptions = CompileOptions {
        inject_morph_markers: false,
        smart_wire_keys: false,
    };
    const MORPH: CompileOptions = CompileOptions {
        inject_morph_markers: true,
        smart_wire_keys: false,
    };
    const KEYS: CompileOptions = CompileOptions {
        inject_morph_markers: false,
        smart_wire_keys: true,
    };
    const ALL: CompileOptions = CompileOptions {
        inject_morph_markers: true,
        smart_wire_keys: true,
    };

    fn identity() -> TemplateIdentity {
        TemplateIdentity {
            name: "counter".to_string(),
            source: "livewire.counter".to_string(),
        }
    }

    fn hash() -> String {
        identity().hash()
    }

    fn run(source: &str, options: CompileOptions) -> String {
        compile(source, &identity(), options)
    }

    fn compiled(source: &str) -> Compiled {
        compile_with_islands(source, &identity(), NO_OPTIONS)
    }

    #[test]
    fn a_self_closing_tag_becomes_the_livewire_expression() {
        let source = r#"<div><livewire:post-row :post="post" wire:key="row-1" class="p-4" /></div>"#;

        assert_eq!(
            run(source, NO_OPTIONS),
            r#"<div>{{ livewire('post-row', {'post': post, 'class': 'p-4'}, 'row-1') }}</div>"#
        );
    }

    #[test]
    fn a_paired_tag_compiles_its_slot() {
        assert_eq!(
            run("<livewire:counter>Hello</livewire:counter>", NO_OPTIONS),
            "{% set lw_slot_0 %}Hello{% endset %}{{ livewire('counter', {'slot': lw_slot_0}, none) }}"
        );
    }

    #[test]
    fn slot_content_is_compiled_too() {
        assert_eq!(
            run(
                "<livewire:counter>@this.now() @entangle('open')</livewire:counter>",
                NO_OPTIONS
            ),
            "{% set lw_slot_0 %}$wire.now() $wire.entangle('open'){% endset %}\
             {{ livewire('counter', {'slot': lw_slot_0}, none) }}"
        );
    }

    #[test]
    fn the_livewire_directive_accepts_php_arrays_keys_and_json_objects() {
        assert_eq!(
            run("@livewire('counter', ['step' => 2], key: 'c1')", NO_OPTIONS),
            "{{ livewire('counter', {'step': 2}, 'c1') }}"
        );

        assert_eq!(
            run(r#"@livewire("counter", {"step": 2})"#, NO_OPTIONS),
            r#"{{ livewire("counter", {'step': 2}, none) }}"#
        );

        assert_eq!(
            run("@livewire('counter', [], key('c2'))", NO_OPTIONS),
            "{{ livewire('counter', {}, 'c2') }}"
        );
    }

    #[test]
    fn the_livewire_directive_converts_nested_arrays() {
        assert_eq!(
            run("@livewire('x', ['a' => ['b' => 1], 'list' => [1, 2]])", NO_OPTIONS),
            "{{ livewire('x', {'a': {'b': 1}, 'list': [1, 2]}, none) }}"
        );
    }

    #[test]
    fn this_becomes_wire() {
        assert_eq!(
            run(r#"<button wire:click="@this.increment">Go</button>"#, NO_OPTIONS),
            r#"<button wire:click="$wire.increment">Go</button>"#
        );
    }

    #[test]
    fn entangle_becomes_wire_entangle_with_its_modifier() {
        assert_eq!(
            run(r#"<div x-data="{ open: @entangle('open') }"></div>"#, NO_OPTIONS),
            r#"<div x-data="{ open: $wire.entangle('open') }"></div>"#
        );

        assert_eq!(run("@entangle('open').live", NO_OPTIONS), "$wire.entangle('open').live");
        assert_eq!(
            run("@entangle('open').defer", NO_OPTIONS),
            "$wire.entangle('open').defer"
        );
    }

    #[test]
    fn assets_and_scripts_become_jinja_blocks() {
        assert_eq!(
            run("@assets<script src=\"/a.js\"></script>@endassets", NO_OPTIONS),
            "{% livewire_assets %}<script src=\"/a.js\"></script>{% endlivewire_assets %}"
        );

        assert_eq!(
            run("@script console.log('a') @endscript", NO_OPTIONS),
            "{% livewire_script %} console.log('a') {% endlivewire_script %}"
        );
    }

    #[test]
    fn teleport_becomes_a_template() {
        assert_eq!(
            run("@teleport('#modal')<div>x</div>@endteleport", NO_OPTIONS),
            "<template x-teleport=\"#modal\"><div>x</div></template>"
        );
    }

    #[test]
    fn persist_becomes_a_div() {
        assert_eq!(
            run("@persist('player')<div>x</div>@endpersist", NO_OPTIONS),
            "<div x-persist=\"player\"><div>x</div></div>"
        );
    }

    #[test]
    fn an_island_emits_a_placeholder_call_and_extracts_its_body() {
        let named = format!("{}-0", hash());
        let output = run("@island(name: 'timer')<p>t</p>@endisland", NO_OPTIONS);

        assert!(output.contains(&format!("__lw_island_html('{named}')")));
        assert!(!output.contains("<p>t</p>"));

        let extracted = compiled("@island(name: 'timer')<p>t</p>@endisland");
        assert_eq!(extracted.islands.len(), 1);
        assert_eq!(extracted.islands[0].name, "timer");
        assert_eq!(extracted.islands[0].token, named);
        assert_eq!(extracted.islands[0].source, "<p>t</p>");
        assert!(!extracted.islands[0].source.contains("FRAGMENT"));

        let unnamed = compiled("@island<p>t</p>@endisland");
        assert_eq!(unnamed.islands[0].name, unnamed.islands[0].token);
    }

    #[test]
    fn an_island_placeholder_is_extracted_from_the_body() {
        let source = "@island(name: 'feed', lazy: true)@placeholder<p>wait</p>@endplaceholder<p>ready</p>@endisland";

        let compiled = compiled(source);
        assert_eq!(compiled.islands[0].source.trim(), "<p>ready</p>");

        let placeholder = compiled.islands[0]
            .placeholder
            .as_deref()
            .expect("a placeholder template");
        assert!(placeholder.contains("<p>wait</p>"), "{placeholder}");
        assert!(placeholder.contains("__lw_placeholder_stop()"), "{placeholder}");
        assert!(
            placeholder.contains("{% if not __lw_placeholder_done() %}<p>ready</p>{% endif %}"),
            "the body after the placeholder is guarded: {placeholder}"
        );
    }

    #[test]
    fn a_placeholder_inside_a_conditional_compiles() {
        let source = "@island(name: 'x'){% if show %}@placeholder<p>p {{ count }}</p>@endplaceholder{% endif %}<p>x</p>@endisland";
        let compiled = compiled(source);

        assert!(compiled.errors.is_empty(), "{:?}", compiled.errors);
        assert!(
            !compiled.islands[0].source.contains("<p>p"),
            "{}",
            compiled.islands[0].source
        );
        assert!(compiled.islands[0].source.contains("<p>x</p>"));

        let placeholder = compiled.islands[0]
            .placeholder
            .as_deref()
            .expect("a placeholder template");
        assert!(placeholder.contains("{% if show %}"), "{placeholder}");
        assert!(
            placeholder.contains("{% if not __lw_placeholder_done() %}<p>p {% endif %}"),
            "{placeholder}"
        );
        assert!(
            placeholder.contains("{% if not __lw_placeholder_done() %}{{ count }}{% endif %}"),
            "{placeholder}"
        );
        assert!(placeholder.contains("__lw_placeholder_stop()"), "{placeholder}");
        assert!(
            placeholder.contains("{% if not __lw_placeholder_done() %}<p>x</p>{% endif %}"),
            "{placeholder}"
        );
    }

    #[test]
    fn an_island_with_values_sets_locals() {
        let compiled = compiled("@island(name: 'a', with: {'label': count}){{ label }}@endisland");

        assert_eq!(compiled.islands[0].with, vec![("label".to_owned(), "count".to_owned())]);
    }

    #[test]
    fn an_unclosed_placeholder_is_an_error() {
        let unclosed = compiled("@island(name: 'x')@placeholder<p>p</p>@endisland");
        assert_eq!(unclosed.errors.len(), 1);
        assert!(unclosed.errors[0].contains("missing"), "{}", unclosed.errors[0]);
    }

    #[test]
    fn an_always_or_skipped_island_records_the_option() {
        let always = compiled("@island(name: 'a', always: true)@endisland");
        assert!(always.islands[0].always);

        let skipped = compiled("@island(name: 's', skip: true)@endisland");
        assert!(skipped.islands[0].skip);
    }

    #[test]
    fn islands_nest_with_distinct_tokens() {
        let compiled = compiled("@island(name: 'outer')<div>@island(name: 'inner')x@endisland</div>@endisland");

        assert_eq!(compiled.islands.len(), 2);
        assert!(
            compiled
                .islands
                .iter()
                .any(|island| island.token == format!("{}-0", hash()))
        );
        assert!(
            compiled
                .islands
                .iter()
                .any(|island| island.token == format!("{}-1", hash()))
        );

        let outer = compiled.islands.iter().find(|island| island.name == "outer").unwrap();
        assert!(outer.source.contains("__lw_island_html("));
    }

    #[test]
    fn an_island_carries_its_mode() {
        let compiled = compiled("@island(name: 'feed', mode: 'append')x@endisland");
        assert_eq!(compiled.islands[0].mode, "append");
    }

    #[test]
    fn a_lazy_island_records_its_loading_flag() {
        let deferred = compiled("@island(defer: true)<p>x</p>@endisland");
        assert!(deferred.islands[0].defer);
        assert_eq!(deferred.islands[0].source, "<p>x</p>");

        let lazy = compiled("@island(lazy: true)plain@endisland");
        assert!(lazy.islands[0].lazy);
    }

    #[test]
    fn the_asset_helpers_become_expressions() {
        assert_eq!(
            run("@livewireStyles@livewireScripts@livewireScriptConfig", NO_OPTIONS),
            "{{ livewire_styles() }}{{ livewire_scripts() }}{{ livewire_script_config() }}"
        );
    }

    #[test]
    fn unknown_directives_pass_through_byte_for_byte() {
        for source in [
            "@if ($show) <p>@endif</p>",
            "user@example.com",
            "@unknownDirective('x')",
            "@@livewire('counter')",
            "@foreach($items as $item)@endforeach",
        ] {
            assert_eq!(run(source, ALL), source, "source: {source}");
        }
    }

    #[test]
    fn morph_markers_wrap_conditionals_and_loops() {
        assert_eq!(
            run("{% if show %}a{% endif %}", MORPH),
            format!("{BLOCK_START}{{% if show %}}a{{% endif %}}{BLOCK_END}")
        );

        assert_eq!(
            run("{%- for x in y -%}a{%- endfor -%}", MORPH),
            format!("{BLOCK_START}{{%- for x in y -%}}a{{%- endfor -%}}{BLOCK_END}")
        );
    }

    #[test]
    fn morph_markers_nest() {
        assert_eq!(
            run("{% if a %}{% for x in y %}z{% endfor %}{% endif %}", MORPH),
            format!(
                "{BLOCK_START}{{% if a %}}{BLOCK_START}{{% for x in y %}}z{{% endfor %}}{BLOCK_END}{{% endif %}}{BLOCK_END}"
            )
        );
    }

    #[test]
    fn a_block_inside_an_attribute_gets_no_marker() {
        let source = r#"<div class="{% if active %}on{% endif %}">x</div>"#;

        assert_eq!(run(source, MORPH), source);
    }

    #[test]
    fn script_contents_carry_no_morph_markers() {
        let source = "<script>{% if a %}x{% endif %}</script>";

        assert_eq!(run(source, MORPH), source);
    }

    #[test]
    fn smart_keys_name_a_top_level_component() {
        assert_eq!(
            run("<div><livewire:child /></div>", KEYS),
            format!("<div>{{{{ livewire('child', {{}}, 'lw-{}-0') }}}}</div>", hash())
        );
    }

    #[test]
    fn smart_keys_apply_to_the_livewire_directive() {
        let output = run("@livewire('counter', ['step' => 2])", KEYS);

        assert_eq!(
            output,
            format!("{{{{ livewire('counter', {{'step': 2}}, 'lw-{}-0') }}}}", hash())
        );

        let output = run("@livewire('counter', ['step' => 2])", NO_OPTIONS);

        assert_eq!(output, "{{ livewire('counter', {'step': 2}, none) }}");
    }

    #[test]
    fn smart_keys_use_the_enclosing_loop() {
        let output = run(
            r#"<div>{% for post in posts %}<livewire:post-row :post="post" />{% endfor %}</div>"#,
            KEYS,
        );

        assert!(output.contains("{% set lw_loop_0 = loop %}"));
        assert!(output.contains(&format!("'lw-{}-0' ~ '-' ~ lw_loop_0.index0", hash())));
        assert!(output.contains("{{ livewire('post-row', {'post': post}, "));
        assert!(!output.contains(BLOCK_START));
    }

    #[test]
    fn nested_loops_give_distinct_keys() {
        let output = run(
            "{% for a in xs %}{% for b in ys %}<livewire:row />{% endfor %}{% endfor %}",
            KEYS,
        );

        assert!(output.contains("{% set lw_loop_0 = loop %}"));
        assert!(output.contains("{% set lw_loop_1 = loop %}"));
        assert!(output.contains(&format!(
            "'lw-{}-0' ~ '-' ~ lw_loop_0.index0 ~ '-' ~ lw_loop_1.index0",
            hash()
        )));
    }

    #[test]
    fn a_directive_inside_a_loop_gets_a_loop_key() {
        let output = run("{% for post in posts %}@livewire('post-row'){% endfor %}", KEYS);

        assert!(output.contains("{% set lw_loop_0 = loop %}"));
        assert!(output.contains(&format!("'lw-{}-0' ~ '-' ~ lw_loop_0.index0", hash())));
    }

    #[test]
    fn smart_keys_inside_an_island_keep_the_template_position() {
        let compiled = compile_with_islands(
            "<div>@island(name: 'log')<livewire:child />@endisland</div>",
            &identity(),
            KEYS,
        );
        let island = compiled.islands.first().expect("the island");

        assert!(island.source.contains(&format!("'lw-{}-0'", hash())));
    }

    #[test]
    fn both_options_off_leave_keys_and_comments_out() {
        assert_eq!(
            run("{% for a in xs %}<livewire:row />{% endfor %}", NO_OPTIONS),
            "{% for a in xs %}{{ livewire('row', {}, none) }}{% endfor %}"
        );

        assert_eq!(run("{% if a %}b{% endif %}", NO_OPTIONS), "{% if a %}b{% endif %}");
    }

    #[test]
    fn an_explicit_key_always_wins() {
        assert_eq!(
            run(
                "{% for p in ps %}<livewire:row wire:key=\"k-{{ p.id }}\" />{% endfor %}",
                KEYS
            ),
            "{% for p in ps %}{{ livewire('row', {}, 'k-' ~ (p.id)) }}{% endfor %}"
        );
    }

    #[test]
    fn existing_jinja_is_untouched() {
        let source = "{% set x = 1 %}{{ x }}{# note #}";

        assert_eq!(run(source, ALL), source);
    }

    #[test]
    fn wire_island_attributes_pass_through() {
        let source = r#"<button wire:click="increment" wire:island="foo">Go</button>"#;

        assert_eq!(run(source, ALL), source);
    }

    #[test]
    fn truncated_input_is_left_as_it_stands() {
        for source in [
            "@island",
            "@island(",
            "@endisland",
            "@livewire(",
            "@teleport(",
            "@entangle(",
            "<livewire:counter",
            "<livewire:counter>",
            "{% if x",
            "{{ x",
        ] {
            assert_eq!(run(source, ALL), source, "source: {source}");
        }
    }

    #[test]
    fn compiling_the_same_source_twice_gives_the_same_string() {
        let source = "<livewire:row />@island(name: 'a')x@endisland";

        assert_eq!(run(source, ALL), run(source, ALL));
    }
}
