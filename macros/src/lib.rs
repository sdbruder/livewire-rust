//! The derives that make a Rust struct a Livewire component.
//!
//! [`LivewireComponent`](macro@LivewireComponent) writes the wire-public state: what crosses the
//! wire, in which order, and which fields the browser may not touch. [`component`](macro@component)
//! writes the lifecycle forwarding and the action dispatch, so an inherent method is reachable from
//! the browser only when it appears in the annotated implementation.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    Attribute, FnArg, Ident, ImplItem, ItemImpl, ItemStruct, LitStr, Path, ReturnType, Token, Type, parse_macro_input,
};

/// Makes a struct a Livewire component's state: its wire-public fields, their rules, and the view it
/// renders by default.
///
/// ```ignore
/// #[derive(Default, LivewireComponent)]
/// #[livewire(view = "livewire.counter")]
/// struct Counter {
///     count: i32,
///     #[livewire(locked)]
///     id: String,
///     #[livewire(skip)]
///     cache: Vec<String>,
/// }
/// ```
///
/// The struct must implement `Default`, because a later request rebuilds it from its snapshot and
/// then reads the fields the snapshot holds.
///
/// Field attributes:
///
/// | Attribute | Meaning |
/// | --- | --- |
/// | `skip` | Never crosses the wire; keeps its default |
/// | `locked` | Crosses the wire, but the browser may not change it |
/// | `modelable` | A parent may bind it with `wire:model` |
/// | `reactive` | A parent's change resets the component |
/// | `synth(path::to::Synth)` | A synthesizer reads and writes it |
/// | `form` | A struct of wire-public fields crosses the wire as one object |
/// | `url` / `url(as = "q", use = "replace", always_show = true, except = "a")` | Follows the query string |
/// | `session` / `session(key = "component-key")` | Persists in the session |
/// | `validate(required, max_length(255))` | Validation rules |
#[proc_macro_derive(LivewireComponent, attributes(livewire))]
pub fn livewire_component(input: TokenStream) -> TokenStream {
    let item = parse_macro_input!(input as ItemStruct);

    match derive_state(&item) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// Publishes an implementation's lifecycle hooks and actions to the browser.
///
/// ```ignore
/// #[component]
/// impl Counter {
///     fn mount(&mut self, count: Option<i32>) {
///         self.count = count.unwrap_or(0);
///     }
///
///     fn increment(&mut self, by: i32) {
///         self.count += by;
///     }
/// }
/// ```
///
/// Class options go on the attribute: `layout = "…"`, `title = "…"`, `transition = "…"`, `lazy`,
/// `defer`, and `isolate`. Method options go on the method:
///
/// | Method attribute | Meaning |
/// | --- | --- |
/// | `on = "event"` | The method listens for the event |
/// | `renderless` | The method's response carries no HTML |
/// | `json` | The method answers with JSON |
/// | `async` | The browser sends the call ahead of the others |
/// | `authorize(path::to::policy)` | The policy decides whether the call may run |
#[proc_macro_attribute]
pub fn component(attribute: TokenStream, item: TokenStream) -> TokenStream {
    let options = parse_macro_input!(attribute with ClassOptions::parse);
    let item = parse_macro_input!(item as ItemImpl);

    match generate_component(&item, &options) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

/// One field's `#[livewire(..)]` options.
#[derive(Default)]
struct FieldOptions {
    skip: bool,
    locked: bool,
    modelable: bool,
    reactive: bool,
    model: bool,
    synth: Option<syn::Type>,
    form: bool,
    url: Option<UrlOptions>,
    session: Option<SessionOptions>,
    rules: Vec<String>,
}

#[derive(Default)]
struct UrlOptions {
    as_name: Option<String>,
    push: bool,
    always_show: bool,
    except: Option<String>,
}

#[derive(Default)]
struct SessionOptions {
    key: Option<String>,
}

impl FieldOptions {
    fn parse(attribute: &Attribute) -> syn::Result<Self> {
        let mut options = Self::default();

        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("skip") {
                options.skip = true;
                return Ok(());
            }
            if meta.path.is_ident("locked") {
                options.locked = true;
                return Ok(());
            }
            if meta.path.is_ident("modelable") {
                options.modelable = true;
                return Ok(());
            }
            if meta.path.is_ident("reactive") {
                options.reactive = true;
                return Ok(());
            }
            if meta.path.is_ident("synth") {
                let content;
                syn::parenthesized!(content in meta.input);
                options.synth = Some(content.parse::<syn::Type>()?);
                return Ok(());
            }
            if meta.path.is_ident("model") {
                options.model = true;
                return Ok(());
            }
            if meta.path.is_ident("form") {
                options.form = true;
                return Ok(());
            }
            if meta.path.is_ident("url") {
                options.url = Some(if meta.input.peek(syn::token::Paren) {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    parse_url_options(&content)?
                } else {
                    UrlOptions::default()
                });
                return Ok(());
            }
            if meta.path.is_ident("session") {
                options.session = Some(if meta.input.peek(syn::token::Paren) {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    parse_session_options(&content)?
                } else {
                    SessionOptions::default()
                });
                return Ok(());
            }
            if meta.path.is_ident("validate") {
                let content;
                syn::parenthesized!(content in meta.input);
                options.rules = parse_rules(&content)?;
                return Ok(());
            }

            Err(meta.error(
                "unknown `#[livewire(..)]` field option: expected skip, locked, modelable, reactive, \
                 synth(..), url(..), session(..), or validate(..)",
            ))
        })?;

        if options.model && (options.synth.is_some() || options.session.is_some() || options.skip) {
            return Err(syn::Error::new_spanned(
                attribute,
                "`model` cannot be combined with `synth`, `session`, or `skip`: the reference is its \
                 own wire form",
            ));
        }

        if options.form && (options.synth.is_some() || options.session.is_some() || options.locked || options.skip) {
            return Err(syn::Error::new_spanned(
                attribute,
                "`form` cannot be combined with `synth`, `session`, `locked`, or `skip`: a form object \
                 carries its own fields",
            ));
        }

        if options.skip && (options.locked || options.modelable || options.reactive || options.synth.is_some()) {
            return Err(syn::Error::new_spanned(
                attribute,
                "`skip` cannot be combined with `locked`, `modelable`, `reactive`, or `synth`: a \
                 skipped field never crosses the wire",
            ));
        }

        Ok(options)
    }
}

/// Parses `as = "q", use = "replace", always_show = true, except = "…"`.
///
/// `as` and `use` are Rust keywords, so the group is read as token trees instead of through syn's
/// structured parsing, which refuses a keyword where it expects an identifier.
fn parse_url_options(content: ParseStream<'_>) -> syn::Result<UrlOptions> {
    let mut options = UrlOptions::default();
    let entries = entries(content)?;
    let mut index = 0;

    while index < entries.len() {
        let key = entries[index].clone();
        let Some(value) = entries.get(index + 2).cloned() else {
            return Err(syn::Error::new(key.span(), "each `url(..)` option needs `key = value`"));
        };
        index += 3;

        match key.to_string().as_str() {
            "as" => options.as_name = Some(string(&value)?),
            "use" => match string(&value)?.as_str() {
                "push" => options.push = true,
                "replace" => options.push = false,
                other => {
                    return Err(syn::Error::new(
                        value.span(),
                        format!("`url(use = ..)` accepts `push` or `replace`, not `{other}`"),
                    ));
                }
            },
            "always_show" => {
                let always = match value.to_string().as_str() {
                    "true" => true,
                    "false" => false,
                    other => {
                        return Err(syn::Error::new(
                            value.span(),
                            format!("`url(always_show = ..)` accepts `true` or `false`, not `{other}`"),
                        ));
                    }
                };
                options.always_show = always;
            }
            "except" => options.except = Some(string(&value)?),
            other => {
                return Err(syn::Error::new(
                    key.span(),
                    format!("unknown `url(..)` option `{other}`: expected as, use, always_show, or except"),
                ));
            }
        }
    }

    Ok(options)
}

/// Parses `key = "component-key"`, whose keys and values are ordinary identifiers.
fn parse_session_options(content: ParseStream<'_>) -> syn::Result<SessionOptions> {
    let mut options = SessionOptions::default();
    let entries = entries(content)?;
    let mut index = 0;

    while index < entries.len() {
        let key = entries[index].clone();
        let Some(value) = entries.get(index + 2).cloned() else {
            return Err(syn::Error::new(
                key.span(),
                "each `session(..)` option needs `key = value`",
            ));
        };
        index += 3;

        match key.to_string().as_str() {
            "key" => options.key = Some(string(&value)?),
            other => {
                return Err(syn::Error::new(
                    key.span(),
                    format!("unknown `session(..)` option `{other}`: expected key"),
                ));
            }
        }
    }

    Ok(options)
}

/// The `key`, `=` and `value` tokens of an options group, in order.
fn entries(content: ParseStream<'_>) -> syn::Result<Vec<proc_macro2::TokenTree>> {
    let tokens: proc_macro2::TokenStream = content.parse()?;

    Ok(tokens
        .into_iter()
        .filter(|token| !matches!(token, proc_macro2::TokenTree::Punct(punct) if punct.as_char() == ','))
        .collect())
}

/// A token that must be a string literal.
fn string(token: &proc_macro2::TokenTree) -> syn::Result<String> {
    match token {
        proc_macro2::TokenTree::Literal(literal) => {
            syn::parse_str::<LitStr>(&literal.to_string()).map(|literal| literal.value())
        }
        other => Err(syn::Error::new(other.span(), "expected a string literal")),
    }
}

/// Parses validation rules such as `required, max_length(255)` into the framework's rule syntax.
/// One declared rule as the constructor call the generated `validation_rules` builds.
fn rule_constructor(rule: &str) -> syn::Result<TokenStream2> {
    let (name, argument) = match rule.split_once('(') {
        Some((name, rest)) => (name, Some(rest.trim_end_matches(')'))),
        None => (rule, None),
    };

    fn literal(value: &str) -> TokenStream2 {
        let value = value.trim().trim_matches('"');
        let literal = syn::LitStr::new(value, proc_macro2::Span::call_site());
        quote!(#literal)
    }

    fn list(value: &str) -> Vec<TokenStream2> {
        value
            .split(['|', ','])
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(literal)
            .collect()
    }

    fn number(value: &str) -> syn::Result<TokenStream2> {
        value
            .trim()
            .parse::<i64>()
            .map(|number| quote!(#number))
            .map_err(|_| syn::Error::new(proc_macro2::Span::call_site(), "this rule takes a whole number"))
    }

    let path = match (name, argument) {
        ("required", None) => quote!(::livewire::__private::Rule::required()),
        ("string", None) => quote!(::livewire::__private::Rule::string()),
        ("email", None) => quote!(::livewire::__private::Rule::email()),
        ("accepted", None) => quote!(::livewire::__private::Rule::accepted()),
        ("declined", None) => quote!(::livewire::__private::Rule::declined()),
        ("filled", None) => quote!(::livewire::__private::Rule::filled()),
        ("present", None) => quote!(::livewire::__private::Rule::present()),
        ("missing", None) => quote!(::livewire::__private::Rule::missing()),
        ("date", None) => quote!(::livewire::__private::Rule::date()),
        ("uuid", None) => quote!(::livewire::__private::Rule::uuid()),
        ("ip", None) => quote!(::livewire::__private::Rule::ip()),
        ("json", None) => quote!(::livewire::__private::Rule::json()),
        ("alpha", None) => quote!(::livewire::__private::Rule::alpha()),
        ("alpha_dash", None) => quote!(::livewire::__private::Rule::alpha_dash()),
        ("alpha_num", None) => quote!(::livewire::__private::Rule::alpha_num()),
        ("ascii", None) => quote!(::livewire::__private::Rule::ascii()),
        ("lowercase", None) => quote!(::livewire::__private::Rule::lowercase()),
        ("uppercase", None) => quote!(::livewire::__private::Rule::uppercase()),
        ("confirmed", None) => quote!(::livewire::__private::Rule::confirmed()),
        ("file", None) => quote!(::livewire::__private::Rule::file()),
        ("image", None) => quote!(::livewire::__private::Rule::image()),
        ("bail", None) => quote!(::livewire::__private::Rule::bail()),
        ("boolean", None) => {
            quote!(::livewire::__private::Rule::one_of(["0", "1", "true", "false"]))
        }
        ("integer", None) => quote!(::livewire::__private::Rule::regex("^-?[0-9]+$").expect("a whole-number pattern")),
        ("numeric", None) => {
            quote!(::livewire::__private::Rule::regex(r"^-?[0-9]+(?:\.[0-9]+)?$").expect("a number pattern"))
        }
        ("url", None) => quote!(::livewire::__private::Rule::url(["http", "https"])),
        ("url", Some(schemes)) => {
            let schemes = list(schemes);
            quote!(::livewire::__private::Rule::url([#(#schemes),*]))
        }
        ("min_length", Some(value)) => {
            let length: usize = value
                .parse()
                .map_err(|_| syn::Error::new(proc_macro2::Span::call_site(), "`min_length` takes a number"))?;
            quote!(::livewire::__private::Rule::min_length(#length))
        }
        ("max_length", Some(value)) => {
            let length: usize = value
                .parse()
                .map_err(|_| syn::Error::new(proc_macro2::Span::call_site(), "`max_length` takes a number"))?;
            quote!(::livewire::__private::Rule::max_length(#length))
        }
        ("digits", Some(value)) => {
            let count: usize = value
                .parse()
                .map_err(|_| syn::Error::new(proc_macro2::Span::call_site(), "`digits` takes a number"))?;
            quote!(::livewire::__private::Rule::digits(#count))
        }
        ("min_value", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::min_value(#n))
        }
        ("max_value", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::max_value(#n))
        }
        ("gt", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::gt(#n))
        }
        ("gte", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::gte(#n))
        }
        ("lt", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::lt(#n))
        }
        ("lte", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::lte(#n))
        }
        ("multiple_of", Some(value)) => {
            let n = number(value)?;
            quote!(::livewire::__private::Rule::multiple_of(#n))
        }
        ("between", Some(value)) => {
            let (min, max) = value.split_once(',').ok_or_else(|| {
                syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "`between` takes two numbers: write `validate(between(1, 10))`",
                )
            })?;
            let min = number(min)?;
            let max = number(max)?;
            quote!(::livewire::__private::Rule::between(#min, #max))
        }
        ("one_of", Some(value)) | ("in", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::one_of([#(#items),*]))
        }
        ("not_one_of", Some(value)) | ("not_in", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::not_one_of([#(#items),*]))
        }
        ("mimes", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::mimes([#(#items),*]))
        }
        ("extensions", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::extensions([#(#items),*]))
        }
        ("starts_with", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::starts_with([#(#items),*]))
        }
        ("ends_with", Some(value)) => {
            let items = list(value);
            quote!(::livewire::__private::Rule::ends_with([#(#items),*]))
        }
        ("same", Some(field)) => {
            let field = literal(field);
            quote!(::livewire::__private::Rule::same(#field))
        }
        ("different", Some(field)) => {
            let field = literal(field);
            quote!(::livewire::__private::Rule::different(#field))
        }
        ("after", Some(date)) => {
            let date = literal(date);
            quote!(::livewire::__private::Rule::after(#date))
        }
        ("before", Some(date)) => {
            let date = literal(date);
            quote!(::livewire::__private::Rule::before(#date))
        }
        ("after_or_equal", Some(date)) => {
            let date = literal(date);
            quote!(::livewire::__private::Rule::after_or_equal(#date))
        }
        ("before_or_equal", Some(date)) => {
            let date = literal(date);
            quote!(::livewire::__private::Rule::before_or_equal(#date))
        }
        ("date_equals", Some(date)) => {
            let date = literal(date);
            quote!(::livewire::__private::Rule::date_equals(#date))
        }
        ("date_format", Some(formats)) => {
            let formats = list(formats);
            quote!(::livewire::__private::Rule::date_format([#(#formats),*])
                .expect("a valid date format"))
        }
        ("regex", Some(pattern)) => {
            let pattern = literal(pattern);
            quote!(::livewire::__private::Rule::regex(#pattern)
                .expect("a valid regular expression"))
        }
        ("not_regex", Some(pattern)) => {
            let pattern = literal(pattern);
            quote!(::livewire::__private::Rule::not_regex(#pattern)
                .expect("a valid regular expression"))
        }
        _ => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                format!("unsupported validation rule `{name}`; the supported list is in docs/reference.html"),
            ));
        }
    };

    Ok(path)
}

/// The synthesizer a field's value goes through: the path it names, or the reference its `model`
/// type declares.
fn synth_type(ty: &syn::Type, options: &FieldOptions) -> syn::Result<Option<TokenStream2>> {
    if let Some(synth) = &options.synth {
        return Ok(Some(quote!(#synth)));
    }

    if !options.model {
        return Ok(None);
    }

    let (_, shape) = model_type(ty)?;
    if matches!(
        shape,
        ModelShape::Direct | ModelShape::DirectOptional | ModelShape::DirectList
    ) {
        return Ok(None);
    }

    // Every reference shape implements `Synth`, so the declared type is the synthesizer.
    Ok(Some(quote!(#ty)))
}

/// The shape a `model` field declares.
#[derive(Clone, Copy, PartialEq)]
enum ModelShape {
    /// `ModelRef<T>`.
    Plain,
    /// `Option<ModelRef<T>>`.
    Optional,
    /// `Vec<ModelRef<T>>`.
    List,
    /// `LazyModel<T>`, whose row is fetched in the update's async phase.
    Lazy,
    /// `LazyCollection<T>`, whose rows are fetched in one batch in the update's async phase.
    LazyCollection,
    /// A direct `T`.
    Direct,
    /// A direct `Option<T>`.
    DirectOptional,
    /// A direct `Vec<T>`.
    DirectList,
}

fn is_model_ref(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else { return false };
    path.path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "ModelRef")
}

/// The model type inside a `model` field's declaration, and the shape around it.
fn model_type(ty: &syn::Type) -> syn::Result<(syn::Type, ModelShape)> {
    let wrong = || {
        syn::Error::new_spanned(
            ty,
            "a `model` field is declared as `ModelRef<Model>`, `Option<ModelRef<Model>>`, \
             `Vec<ModelRef<Model>>`, `LazyModel<Model>`, or `LazyCollection<Model>`, as in \
             `pub post: ModelRef<Post>`",
        )
    };

    fn single_type(segment: &syn::PathSegment) -> syn::Result<syn::Type> {
        let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
            return Err(syn::Error::new_spanned(segment, "expected exactly one type argument"));
        };

        arguments
            .args
            .iter()
            .find_map(|argument| match argument {
                syn::GenericArgument::Type(ty) => Some(ty.clone()),
                _ => None,
            })
            .ok_or_else(|| syn::Error::new_spanned(segment, "expected exactly one type argument"))
    }

    let syn::Type::Path(path) = ty else {
        return Err(wrong());
    };

    let segment = path.path.segments.last().ok_or_else(wrong)?;

    match segment.ident.to_string().as_str() {
        "ModelRef" => Ok((single_type(segment)?, ModelShape::Plain)),
        "LazyModel" => Ok((single_type(segment)?, ModelShape::Lazy)),
        "LazyCollection" => Ok((single_type(segment)?, ModelShape::LazyCollection)),
        "Option" | "Vec" => {
            let optional = segment.ident == "Option";
            let inner = single_type(segment)?;
            if is_model_ref(&inner) {
                let (model, inner_shape) = model_type(&inner)?;
                if inner_shape != ModelShape::Plain {
                    return Err(wrong());
                }
                Ok((
                    model,
                    if optional {
                        ModelShape::Optional
                    } else {
                        ModelShape::List
                    },
                ))
            } else {
                Ok((
                    inner,
                    if optional {
                        ModelShape::DirectOptional
                    } else {
                        ModelShape::DirectList
                    },
                ))
            }
        }
        _ => Ok((ty.clone(), ModelShape::Direct)),
    }
}

fn parse_rules(content: ParseStream<'_>) -> syn::Result<Vec<String>> {
    let mut rules = Vec::new();

    for rule in Punctuated::<syn::Meta, Token![,]>::parse_terminated(content)? {
        match rule {
            syn::Meta::Path(path) => rules.push(path.to_token_stream().to_string().replace(' ', "")),
            syn::Meta::List(list) => {
                let name = list.path.to_token_stream().to_string().replace(' ', "");
                let arguments = list.tokens.to_string().replace(' ', "");
                rules.push(format!("{name}({arguments})"));
            }
            syn::Meta::NameValue(value) => {
                return Err(syn::Error::new_spanned(
                    value,
                    "a validation rule takes no `=` value: write `validate(max_length(255))`",
                ));
            }
        }
    }

    Ok(rules)
}

/// Turns `PostEditor` into `post-editor`, so a type's default view matches its component name.
fn kebab_case(ident: &Ident) -> String {
    let name = ident.to_string();
    let mut out = String::with_capacity(name.len() + 4);

    for (index, character) in name.char_indices() {
        if character.is_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.extend(character.to_lowercase());
        } else {
            out.push(character);
        }
    }

    out
}

fn derive_state(item: &ItemStruct) -> syn::Result<TokenStream2> {
    let name = &item.ident;

    if !item.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &item.generics,
            "a Livewire component cannot be generic: its fields cross the wire by name",
        ));
    }
    if !matches!(item.fields, syn::Fields::Named(_)) {
        return Err(syn::Error::new_spanned(
            item,
            "a Livewire component needs named fields: its fields cross the wire by name",
        ));
    }

    let mut view: Option<String> = None;
    let mut inline: Option<String> = None;

    for attribute in &item.attrs {
        if !attribute.path().is_ident("livewire") {
            continue;
        }

        attribute.parse_nested_meta(|meta| {
            if meta.path.is_ident("view") {
                view = Some(meta.value()?.parse::<LitStr>()?.value());
                Ok(())
            } else if meta.path.is_ident("inline") {
                inline = Some(meta.value()?.parse::<LitStr>()?.value());
                Ok(())
            } else {
                Err(meta.error("unknown `#[livewire(..)]` struct option: expected view = \"…\" or inline = \"…\""))
            }
        })?;
    }

    if view.is_some() && inline.is_some() {
        return Err(syn::Error::new_spanned(
            item,
            "`view` and `inline` select different templates: use one of them",
        ));
    }

    let mut fields = Vec::new();
    for field in &item.fields {
        let Some(ident) = field.ident.as_ref() else {
            continue;
        };

        let mut options = FieldOptions::default();
        for attribute in &field.attrs {
            if attribute.path().is_ident("livewire") {
                options = FieldOptions::parse(attribute)?;
            }
        }

        fields.push((ident.clone(), field.ty.clone(), options));
    }

    let synth_by_name: std::collections::BTreeMap<String, TokenStream2> = fields
        .iter()
        .filter_map(|(ident, ty, options)| {
            synth_type(ty, options)
                .transpose()
                .map(|synth| synth.map(|synth| (ident.to_string(), synth)))
        })
        .collect::<syn::Result<_>>()?;

    let model_blocks = fields
        .iter()
        .filter(|(_, _, options)| options.model)
        .map(|(ident, ty, _)| {
            let (model, shape) = model_type(ty)?;

            Ok(match shape {
                ModelShape::Plain => quote! {
                    if let ::core::option::Option::Some(key) = self.#ident.unresolved().cloned() {
                        let found = <#model>::query().find(key).await.map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                        self.#ident.found(found)?;
                    }
                },
                ModelShape::Optional => quote! {
                    if let ::core::option::Option::Some(key) = self
                        .#ident
                        .as_ref()
                        .and_then(|reference| reference.unresolved())
                        .cloned()
                    {
                        let found = <#model>::query().find(key).await.map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                        let mut reference = ::livewire::models::ModelRef::<#model>::referencing(key);
                        reference.found(found)?;
                        self.#ident = ::core::option::Option::Some(reference);
                    }
                },
                ModelShape::Lazy => quote! {
                    if let ::core::option::Option::Some(key) = self.#ident.unresolved().cloned() {
                        let found = <#model>::query().find(key).await.map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                        self.#ident.found(found)?;
                    }
                },
                ModelShape::LazyCollection => quote! {
                    let keys = self.#ident.unresolved().to_vec();
                    if !keys.is_empty() {
                        let rows = <#model>::query().find_many(keys.clone()).await.map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                        self.#ident.found(rows)?;
                    }
                },
                ModelShape::Direct | ModelShape::DirectOptional | ModelShape::DirectList => quote! {},
                ModelShape::List => quote! {
                    let keys: ::std::vec::Vec<_> = self
                        .#ident
                        .iter()
                        .filter_map(|reference| reference.unresolved().cloned())
                        .collect();

                    if !keys.is_empty() {
                        let rows = <#model>::query().find_many(keys.clone()).await.map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                        let mut by_key = ::std::collections::HashMap::new();
                        for row in rows {
                            by_key.insert(
                                <#model as ::laravel::model::Model>::META.key.get(&row).clone(),
                                row,
                            );
                        }

                        let mut resolved = ::std::vec::Vec::with_capacity(self.#ident.len());
                        for reference in &self.#ident {
                            let mut reference = reference.clone();
                            if let ::core::option::Option::Some(key) = reference.unresolved().cloned() {
                                reference.found(by_key.remove(&key))?;
                            }
                            resolved.push(reference);
                        }
                        self.#ident = resolved;
                    }
                },
            })
        })
        .collect::<syn::Result<Vec<_>>>()?;

    let render_forms = fields
        .iter()
        .filter(|(_, _, options)| options.form)
        .map(|(ident, ty, _)| {
            let field_name = ident.to_string();
            quote! {
                {
                    let mut fields = ::livewire::__private::serde_json::Map::new();
                    <#ty as ::livewire::component::LivewireState>::dehydrate_fields(&self.#ident, &mut fields);
                    data.insert(
                        ::std::string::String::from(#field_name),
                        ::livewire::__private::serde_json::Value::Object(fields),
                    );
                }
            }
        })
        .collect::<Vec<_>>();

    let legacy_blocks = fields
        .iter()
        .filter(|(_, _, options)| options.model)
        .map(|(ident, ty, _)| {
            let field_name = ident.to_string();
            let Ok((model, shape)) = model_type(ty) else {
                return quote! {};
            };
            match shape {
                ModelShape::Direct => quote! {
                    if context.legacy_model_binding()
                        && let ::core::option::Option::Some(value) = data.get(#field_name)
                    {
                        let key_value = ::livewire::models::legacy_key(value).clone();
                        if key_value.is_null() {
                            // A default row crossed without a key; it is not a lookup.
                            self.#ident = <#model as ::core::default::Default>::default();
                        } else {
                            let key = ::livewire::__private::serde_json::from_value::<
                                <#model as ::laravel::model::Model>::Key,
                            >(key_value).map_err(|error| {
                                ::livewire::error::LivewireError::MalformedPayload(format!(
                                    "the model key is malformed: {error}"
                                ))
                            })?;
                            let row = <#model>::query().find(key.clone()).await.map_err(|error| {
                                ::livewire::error::LivewireError::Database { message: error.to_string() }
                            })?;
                            self.#ident = row.ok_or(::livewire::error::LivewireError::ModelNotFound {
                                class: <#model as ::laravel::model::Model>::META.morph.to_owned(),
                                key: key.to_string(),
                            })?;
                        }
                    }
                },
                ModelShape::DirectOptional => quote! {
                    if context.legacy_model_binding()
                        && let ::core::option::Option::Some(value) = data.get(#field_name)
                    {
                        if ::livewire::models::legacy_key(value).is_null() {
                            self.#ident = ::core::option::Option::None;
                        } else {
                            let key = ::livewire::__private::serde_json::from_value::<
                                <#model as ::laravel::model::Model>::Key,
                            >(::livewire::models::legacy_key(value).clone()).map_err(|error| {
                                ::livewire::error::LivewireError::MalformedPayload(format!(
                                    "the model key is malformed: {error}"
                                ))
                            })?;
                            let row = <#model>::query().find(key.clone()).await.map_err(|error| {
                                ::livewire::error::LivewireError::Database { message: error.to_string() }
                            })?;
                            self.#ident = ::core::option::Option::Some(row.ok_or(
                                ::livewire::error::LivewireError::ModelNotFound {
                                    class: <#model as ::laravel::model::Model>::META.morph.to_owned(),
                                    key: key.to_string(),
                                },
                            )?);
                        }
                    }
                },
                ModelShape::DirectList => quote! {
                    if context.legacy_model_binding()
                        && let ::core::option::Option::Some(value) = data.get(#field_name)
                    {
                        let values = ::livewire::models::legacy_key(value)
                            .as_array()
                            .cloned()
                            .unwrap_or_default();

                        let keys = values
                            .into_iter()
                            .map(|value| {
                                if value.is_null() {
                                    return ::core::result::Result::Ok(::core::option::Option::None);
                                }

                                ::livewire::__private::serde_json::from_value::<
                                    <#model as ::laravel::model::Model>::Key,
                                >(value)
                                .map(::core::option::Option::Some)
                                .map_err(|error| {
                                    ::livewire::error::LivewireError::MalformedPayload(format!(
                                        "the model key is malformed: {error}"
                                    ))
                                })
                            })
                            .collect::<::core::result::Result<::std::vec::Vec<_>, _>>()?;

                        let fetch = keys.iter().flatten().cloned().collect::<::std::vec::Vec<_>>();
                        let rows = if fetch.is_empty() {
                            ::std::vec::Vec::new()
                        } else {
                            <#model>::query().find_many(fetch).await.map_err(|error| {
                                ::livewire::error::LivewireError::Database { message: error.to_string() }
                            })?
                        };

                        let mut by_key = ::std::collections::HashMap::new();
                        for row in rows {
                            by_key.insert(<#model as ::laravel::model::Model>::META.key.get(&row).clone(), row);
                        }

                        self.#ident = keys
                            .into_iter()
                            .map(|key| match key {
                                ::core::option::Option::None => ::core::result::Result::Ok(
                                    <#model as ::core::default::Default>::default(),
                                ),
                                ::core::option::Option::Some(key) => by_key
                                    .remove(&key)
                                    .ok_or(::livewire::error::LivewireError::ModelNotFound {
                                        class: <#model as ::laravel::model::Model>::META.morph.to_owned(),
                                        key: key.to_string(),
                                    }),
                            })
                            .collect::<::core::result::Result<::std::vec::Vec<_>, _>>()?;
                    }
                },
                _ => quote! {},
            }
        })
        .collect::<Vec<_>>();

    let render_models = fields
        .iter()
        .filter(|(_, _, options)| options.model)
        .map(|(ident, ty, _)| {
            let name = ident.to_string();
            let shape = model_type(ty).map(|(_, shape)| shape);

            Ok(match shape? {
                ModelShape::Plain => quote! {
                    if let ::core::option::Option::Some(row) = self.#ident.get()
                        && let ::core::result::Result::Ok(value) = ::livewire::__private::serde_json::to_value(row)
                    {
                        data.insert(::std::string::String::from(#name), value);
                    }
                },
                ModelShape::Optional => quote! {
                    match self.#ident.as_ref().and_then(|reference| reference.get()) {
                        ::core::option::Option::Some(row) => {
                            if let ::core::result::Result::Ok(value) =
                                ::livewire::__private::serde_json::to_value(row)
                            {
                                data.insert(::std::string::String::from(#name), value);
                            }
                        }
                        ::core::option::Option::None => {
                            data.insert(::std::string::String::from(#name), ::livewire::__private::serde_json::Value::Null);
                        }
                    }
                },
                ModelShape::List => quote! {
                    let rows = self
                        .#ident
                        .iter()
                        .filter_map(|reference| reference.get())
                        .filter_map(|row| ::livewire::__private::serde_json::to_value(row).ok())
                        .collect::<::std::vec::Vec<_>>();
                    data.insert(::std::string::String::from(#name), ::livewire::__private::serde_json::Value::Array(rows));
                },
                ModelShape::Lazy => quote! {
                    if let ::core::option::Option::Some(row) = self.#ident.get()
                        && let ::core::result::Result::Ok(value) = ::livewire::__private::serde_json::to_value(row)
                    {
                        data.insert(::std::string::String::from(#name), value);
                    }
                },
                ModelShape::LazyCollection => quote! {
                    let rows = self
                        .#ident
                        .get()
                        .iter()
                        .filter_map(|row| ::livewire::__private::serde_json::to_value(row).ok())
                        .collect::<::std::vec::Vec<_>>();
                    data.insert(::std::string::String::from(#name), ::livewire::__private::serde_json::Value::Array(rows));
                },
                ModelShape::Direct => quote! {
                    if let ::core::result::Result::Ok(value) = ::livewire::__private::serde_json::to_value(&self.#ident) {
                        data.insert(::std::string::String::from(#name), value);
                    }
                },
                ModelShape::DirectOptional => quote! {
                    match &self.#ident {
                        ::core::option::Option::Some(row) => {
                            if let ::core::result::Result::Ok(value) = ::livewire::__private::serde_json::to_value(row) {
                                data.insert(::std::string::String::from(#name), value);
                            }
                        }
                        ::core::option::Option::None => {
                            data.insert(::std::string::String::from(#name), ::livewire::__private::serde_json::Value::Null);
                        }
                    }
                },
                ModelShape::DirectList => quote! {
                    if let ::core::result::Result::Ok(value) = ::livewire::__private::serde_json::to_value(&self.#ident) {
                        data.insert(::std::string::String::from(#name), value);
                    }
                },
            })
        })
        .collect::<syn::Result<Vec<_>>>()?;

    let wire_fields = fields
        .iter()
        .filter(|(_, _, options)| !options.skip)
        .map(|(ident, ty, options)| {
            let field_name = ident.to_string();
            let locked = options.locked;
            let modelable = options.modelable;
            let reactive = options.reactive;

            let url = match &options.url {
                None => quote!(::core::option::Option::None),
                Some(url) => {
                    let as_name = match &url.as_name {
                        None => quote!(::core::option::Option::None),
                        Some(name) => quote!(::core::option::Option::Some(#name)),
                    };
                    let push = url.push;
                    let always_show = url.always_show;
                    let except = url.except.clone().unwrap_or_default();
                    quote!(::core::option::Option::Some(::livewire::component::UrlBinding {
                        as_name: #as_name,
                        push: #push,
                        always_show: #always_show,
                        except: #except,
                    }))
                }
            };

            let session = match &options.session {
                None => quote!(::core::option::Option::None),
                Some(session) => {
                    let key = match &session.key {
                        None => quote!(::core::option::Option::None),
                        Some(key) => quote!(::core::option::Option::Some(#key)),
                    };
                    quote!(::core::option::Option::Some(::livewire::component::SessionBinding { key: #key }))
                }
            };

            let synth = if options.form {
                quote!(::core::option::Option::Some("form"))
            } else {
                match synth_by_name.get(&field_name) {
                    None => quote!(::core::option::Option::None),
                    Some(path) => quote!(::core::option::Option::Some(<#path as ::livewire::synthesizers::Synth>::KEY)),
                }
            };

            let rules = &options.rules;
            let type_name = quote!(#ty).to_string().replace(' ', "");

            quote! {
                ::livewire::component::WireField {
                    name: #field_name,
                    locked: #locked,
                    modelable: #modelable,
                    reactive: #reactive,
                    url: #url,
                    session: #session,
                    synth: #synth,
                    rules: &[#(#rules),*],
                    type_name: #type_name,
                }
            }
        });

    let dehydrate = fields
        .iter()
        .filter(|(_, _, options)| !options.skip)
        .map(|(ident, ty, options)| {
            let field_name = ident.to_string();

            if let Some(path) = synth_by_name.get(&field_name) {
                return quote! {
                    if let ::core::option::Option::Some((value, meta)) =
                        <#path as ::livewire::synthesizers::Synth>::dehydrate(&self.#ident)
                    {
                        data.insert(::std::string::String::from(#field_name), value);
                        synth_meta.insert(::std::string::String::from(#field_name), ::livewire::__private::serde_json::Value::Object(meta));
                    }
                };
            }

            if options.model {
                let Ok((model, shape)) = model_type(ty) else {
                    return quote! {};
                };
                let value = match shape {
                    ModelShape::Direct => quote!(::livewire::models::legacy_value::<#model>(&self.#ident)),
                    ModelShape::DirectOptional => quote!(::livewire::models::legacy_optional_value::<#model>(&self.#ident)),
                    ModelShape::DirectList => quote!(::livewire::models::legacy_list_value::<#model>(&self.#ident)),
                    _ => quote!(::livewire::__private::serde_json::Value::Null),
                };
                if matches!(shape, ModelShape::Direct | ModelShape::DirectOptional | ModelShape::DirectList) {
                    return quote! {
                        data.insert(::std::string::String::from(#field_name), #value);
                    };
                }
            }

            if options.form {
                // A form object crosses as a tagged tuple of its fields and the form key.
                return quote! {
                    {
                        let mut fields = ::livewire::__private::serde_json::Map::new();
                        <#ty as ::livewire::component::LivewireState>::dehydrate_fields(&self.#ident, &mut fields);
                        data.insert(
                            ::std::string::String::from(#field_name),
                            ::livewire::__private::serde_json::Value::Array(vec![
                                ::livewire::__private::serde_json::Value::Object(fields),
                                ::livewire::__private::serde_json::Value::Object(
                                    ::livewire::__private::serde_json::Map::from_iter([(
                                        ::std::string::String::from("s"),
                                        ::livewire::__private::serde_json::Value::from("form"),
                                    )]),
                                ),
                            ]),
                        );
                    }
                };
            }

            if let Some(session) = &options.session {
                let key = match &session.key {
                    None => quote!(::core::option::Option::None),
                    Some(key) => quote!(::core::option::Option::Some(#key)),
                };
                // The value still reaches the template, which renders it; the snapshot builder drops
                // it again so that it does not also cross the wire.
                return quote! {
                    {
                        let session_key = ::livewire::session::property_key(
                            <Self as ::livewire::component::LivewireState>::component_name(),
                            #field_name,
                            #key,
                            |path| ::livewire::component::lookup_scalar(data, path),
                        );
                        let value = ::livewire::component::to_wire(&self.#ident);
                        ::livewire::session::put(&session_key, &value);
                        data.insert(::std::string::String::from(#field_name), value);
                    }
                };
            }

            quote! {
                data.insert(
                    ::std::string::String::from(#field_name),
                    ::livewire::component::to_wire(&self.#ident),
                );
            }
        });

    let hydrate = fields
        .iter()
        .filter(|(_, _, options)| !options.skip)
        .map(|(ident, ty, options)| {
            let field_name = ident.to_string();

            if let Some(path) = synth_by_name.get(&field_name) {
                return quote! {
                    if let ::core::option::Option::Some(value) = data.get(#field_name) {
                        self.#ident = <#path as ::livewire::synthesizers::Synth>::hydrate(
                            value,
                            meta.and_then(|meta| meta.get(#field_name)).and_then(|meta| meta.as_object()),
                        )
                        .map_err(|error| ::livewire::error::LivewireError::HydrationFailed {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                            message: error.to_string(),
                        })?;
                    }
                };
            }

            if options.model
                && let Ok((_, shape)) = model_type(ty)
                && matches!(
                    shape,
                    ModelShape::Direct | ModelShape::DirectOptional | ModelShape::DirectList
                )
            {
                return quote! {};
            }

            if options.form {
                // Only the fields present are read, so a consolidated update that carries one path
                // of the form leaves its siblings alone.
                return quote! {
                    if let ::core::option::Option::Some(value) = data.get(#field_name) {
                        let value = match value {
                            ::livewire::__private::serde_json::Value::Array(parts) if parts.len() == 2 => &parts[0],
                            value => value,
                        };
                        if let ::livewire::__private::serde_json::Value::Object(fields) = value {
                            <#ty as ::livewire::component::LivewireState>::hydrate_fields(&mut self.#ident, fields)?;
                        }
                    }
                };
            }

            if let Some(session) = &options.session {
                let key = match &session.key {
                    None => quote!(::core::option::Option::None),
                    Some(key) => quote!(::core::option::Option::Some(#key)),
                };
                return quote! {
                    {
                        let session_key = ::livewire::session::property_key(
                            <Self as ::livewire::component::LivewireState>::component_name(),
                            #field_name,
                            #key,
                            |path| ::livewire::component::lookup_scalar(data, path),
                        );
                        if let ::core::option::Option::Some(value) = data
                            .get(#field_name)
                            .cloned()
                            .or_else(|| ::livewire::session::get(&session_key))
                        {
                            match ::livewire::__private::serde_json::from_value::<#ty>(value) {
                                ::core::result::Result::Ok(value) => self.#ident = value,
                                ::core::result::Result::Err(_) => {
                                    ::livewire::session::forget(&session_key);
                                }
                            }
                        }
                    }
                };
            }

            quote! {
                if let ::core::option::Option::Some(value) = data.get(#field_name) {
                    self.#ident = ::livewire::component::coerce::<#ty>(&value).map_err(|error| {
                        ::livewire::error::LivewireError::HydrationFailed {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                            message: error.to_string(),
                        }
                    })?;
                }
            }
        });

    let (setters, query_setters): (Vec<_>, Vec<_>) = fields
        .iter()
        .filter(|(_, _, options)| !options.skip)
        .map(|(ident, ty, options)| {
            let field_name = ident.to_string();

            if options.locked {
                let arm = quote! {
                    #field_name => {
                        return ::core::result::Result::Err(::livewire::error::LivewireError::LockedProperty {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                        });
                    }
                };
                return Ok((arm.clone(), arm));
            }

            if options.model
                && let Ok((_, shape)) = model_type(ty)
                && matches!(shape, ModelShape::Direct | ModelShape::DirectOptional | ModelShape::DirectList)
            {
                let arm = quote! {
                    #field_name => {
                        return ::core::result::Result::Err(::livewire::error::LivewireError::HydrationFailed {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                            message: ::std::string::String::from("a direct model field is not writable from the wire"),
                        });
                    }
                };
                return Ok((arm.clone(), arm));
            }

            if options.form {
                let arm = quote! {
                    #field_name => {
                        let value = match value {
                            ::livewire::__private::serde_json::Value::Array(parts) if parts.len() == 2 => parts[0].clone(),
                            value => value,
                        };
                        if let ::livewire::__private::serde_json::Value::Object(mut fields) = value {
                            let mut previous = ::livewire::__private::serde_json::Map::new();
                            <#ty as ::livewire::component::LivewireState>::dehydrate_fields(&self.#ident, &mut previous);
                            ::livewire::__private::keep_previous_form_meta(&previous, &mut fields);
                            <#ty as ::livewire::component::LivewireState>::hydrate_fields(&mut self.#ident, &fields)?;
                        } else {
                            return ::core::result::Result::Err(::livewire::error::LivewireError::HydrationFailed {
                                property: ::std::string::String::from(#field_name),
                                component: ::std::string::String::from(
                                    <Self as ::livewire::component::LivewireState>::component_name(),
                                ),
                                message: ::std::string::String::from("a form object is an object of its fields"),
                            });
                        }
                    }
                };
                return Ok((arm.clone(), arm));
            }

            if let Some(path) = synth_by_name.get(&field_name) {
                let arm = quote! {
                    #field_name => {
                        self.#ident = <#path as ::livewire::synthesizers::Synth>::hydrate(&value, ::core::option::Option::None)
                            .map_err(|error| ::livewire::error::LivewireError::HydrationFailed {
                                property: ::std::string::String::from(#field_name),
                                component: ::std::string::String::from(
                                    <Self as ::livewire::component::LivewireState>::component_name(),
                                ),
                                message: error.to_string(),
                            })?;
                    }
                };
                return Ok((arm.clone(), arm));
            }

            let setter = quote! {
                #field_name => {
                    self.#ident = ::livewire::component::coerce::<#ty>(&value).map_err(|error| {
                        ::livewire::error::LivewireError::HydrationFailed {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                            message: error.to_string(),
                        }
                    })?;
                }
            };
            let query_setter = quote! {
                #field_name => {
                    self.#ident = ::livewire::__private::serde_json::from_value::<#ty>(value).map_err(|error| {
                        ::livewire::error::LivewireError::HydrationFailed {
                            property: ::std::string::String::from(#field_name),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                            message: error.to_string(),
                        }
                    })?;
                }
            };

            Ok((setter, query_setter))
        })
        .collect::<syn::Result<Vec<_>>>()?
        .into_iter()
        .unzip();

    let validation_rules = fields
        .iter()
        .filter(|(_, _, options)| !options.rules.is_empty())
        .map(|(ident, _, options)| {
            let name = ident.to_string();
            let constructors = options
                .rules
                .iter()
                .map(|rule| rule_constructor(rule))
                .collect::<syn::Result<Vec<_>>>()?;

            Ok(quote! {
                rules = rules.field(#name, [#(#constructors),*]);
            })
        })
        .collect::<syn::Result<Vec<_>>>()?;

    let default_view = match (view.as_deref(), inline.as_deref()) {
        (Some(view), _) => quote!(::livewire::component::ComponentView::Named(::std::string::String::from(#view))),
        (_, Some(inline)) => quote! {
            ::livewire::component::ComponentView::Inline {
                source: #inline,
                data: {
                    let mut data = ::livewire::__private::serde_json::Map::new();
                    <Self as ::livewire::component::LivewireState>::dehydrate_fields(self, &mut data);
                    data
                },
            }
        },
        _ => {
            let view = format!("livewire.{}", kebab_case(name));
            quote!(::livewire::component::ComponentView::Named(::std::string::String::from(#view)))
        }
    };

    let component_name = kebab_case(name);

    Ok(quote! {
        // Generated bodies carry branches the field list makes dead, such as the empty
        // dehydration of a component whose fields are all skipped; they are not the user's code.
        #[allow(unreachable_code, unused_variables, unused_mut)]
        impl #name {
            /// Fetches the model references this component holds, which the update pipeline calls
            /// before the hooks, the actions, and the render.
            pub(crate) async fn resolve_model_refs(&mut self) -> ::livewire::component::Result<()> {
                #(#model_blocks)*

                ::core::result::Result::Ok(())
            }

            /// Fetches legacy direct model fields before the synchronous hydrate hook.
            pub(crate) async fn resolve_legacy_models(
                &mut self,
                data: &::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value>,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                #(#legacy_blocks)*
                ::core::result::Result::Ok(())
            }
        }

        #[allow(unreachable_code, unused_variables, unused_mut)]
        impl ::livewire::component::LivewireState for #name {
            fn wire_fields() -> &'static [::livewire::component::WireField] {
                &[#(#wire_fields),*]
            }

            fn component_name() -> &'static str {
                #component_name
            }

            fn dehydrate_fields(&self, data: &mut ::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value>) {
                let mut synth_meta = ::livewire::__private::serde_json::Map::new();
                #(#dehydrate)*

                if !synth_meta.is_empty() {
                    data.insert(
                        ::std::string::String::from("__meta__"),
                        ::livewire::__private::serde_json::Value::Object(synth_meta),
                    );
                }
            }

            fn hydrate_fields(
                &mut self,
                data: &::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value>,
            ) -> ::livewire::component::Result<()> {
                let meta = data
                    .get("__meta__")
                    .and_then(::livewire::__private::serde_json::Value::as_object);
                #(#hydrate)*

                ::core::result::Result::Ok(())
            }

            fn set_field(
                &mut self,
                field: &str,
                value: ::livewire::__private::serde_json::Value,
            ) -> ::livewire::component::Result<()> {
                match field {
                    #(#setters)*
                    other => {
                        return ::core::result::Result::Err(::livewire::error::LivewireError::UnknownProperty {
                            property: ::std::string::String::from(other),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                        });
                    }
                }

                ::core::result::Result::Ok(())
            }

            fn set_query_field(
                &mut self,
                field: &str,
                value: ::livewire::__private::serde_json::Value,
            ) -> ::livewire::component::Result<()> {
                match field {
                    #(#query_setters)*
                    other => {
                        return ::core::result::Result::Err(::livewire::error::LivewireError::UnknownProperty {
                            property: ::std::string::String::from(other),
                            component: ::std::string::String::from(
                                <Self as ::livewire::component::LivewireState>::component_name(),
                            ),
                        });
                    }
                }

                ::core::result::Result::Ok(())
            }

            fn render_values(
                &self,
                data: &mut ::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value>,
            ) {
                <Self as ::livewire::component::LivewireState>::dehydrate_fields(self, data);

                #(#render_forms)*

                // A model field shows its row to the template, while the snapshot keeps the
                // reference, so the browser never receives the row.
                #(#render_models)*
            }

            fn default_view(&self) -> ::livewire::component::ComponentView {
                #default_view
            }

            fn validation_rules(&self) -> ::livewire::__private::Rules {
                let mut rules = ::livewire::__private::Rules::new();
                #(#validation_rules)*
                rules
            }
        }
    })
}

/// The class-level options on `#[component(..)]`.
#[derive(Default)]
struct ClassOptions {
    layout: Option<String>,
    title: Option<String>,
    paginate: bool,
    lazy: bool,
    defer: bool,
    isolate: bool,
    transition: Option<String>,
}

impl Parse for ClassOptions {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut options = Self::default();

        while !input.is_empty() {
            let key: Ident = input.parse()?;

            match key.to_string().as_str() {
                "layout" => {
                    input.parse::<Token![=]>()?;
                    options.layout = Some(input.parse::<LitStr>()?.value());
                }
                "title" => {
                    input.parse::<Token![=]>()?;
                    options.title = Some(input.parse::<LitStr>()?.value());
                }
                "transition" => {
                    input.parse::<Token![=]>()?;
                    options.transition = Some(input.parse::<LitStr>()?.value());
                }
                "paginate" => options.paginate = true,
                "lazy" => options.lazy = true,
                "defer" => options.defer = true,
                "isolate" => options.isolate = true,
                other => {
                    return Err(syn::Error::new_spanned(
                        key,
                        format!(
                            "unknown `#[component(..)]` option `{other}`: expected layout, title, \
                             transition, lazy, defer, isolate, or paginate"
                        ),
                    ));
                }
            }

            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }

        Ok(options)
    }
}

/// One public method in the annotated implementation.
/// How an action is authorized: a policy path or a named gate.
enum Authorize {
    /// A function the component calls with itself.
    Policy(Path),
    /// A gate registered once on the component registry.
    Gate(String),
}

impl syn::parse::Parse for Authorize {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(syn::Ident) {
            let fork = input.fork();
            let name: syn::Ident = fork.parse()?;

            if name == "gate" {
                input.parse::<syn::Ident>()?;
                let content;
                syn::parenthesized!(content in input);
                let gate: LitStr = content.parse()?;
                return Ok(Self::Gate(gate.value()));
            }
        }

        input.parse::<Path>().map(Self::Policy)
    }
}

struct Method {
    name: Ident,
    item: syn::ImplItemFn,
    listener: Option<String>,
    renderless: bool,
    json: bool,
    asynchronous: bool,
    authorize: Option<Authorize>,
    computed: bool,
    /// Whether `computed(persist)` was set: the value is cached under the component's ID.
    computed_persist: bool,
    /// Whether `computed(cache)` was set: the value is cached under the component's name.
    computed_cache: bool,
    /// The `seconds` option, or 3600.
    computed_seconds: u64,
    /// The explicit cache key, or `None` for the generated one.
    computed_key: Option<String>,
    /// Cache tags; flushing any of them invalidates the stored value.
    computed_tags: Vec<String>,
}

impl Method {
    fn parameters(&self) -> Vec<(Ident, Type, bool)> {
        parameters(&self.item)
    }

    fn returns_result(&self) -> bool {
        returns_result(&self.item)
    }

    fn returns_value(&self) -> bool {
        match &self.item.sig.output {
            ReturnType::Default => false,
            ReturnType::Type(_, ty) => {
                let rendered = quote!(#ty).to_string().replace(' ', "");
                rendered != "()" && !rendered.starts_with("Result<(),") && !rendered.starts_with("laravel::Result<(),")
            }
        }
    }
}

fn parameters(method: &syn::ImplItemFn) -> Vec<(Ident, Type, bool)> {
    method
        .sig
        .inputs
        .iter()
        .filter_map(|argument| match argument {
            FnArg::Receiver(_) => None,
            FnArg::Typed(typed) => {
                let name = match typed.pat.as_ref() {
                    syn::Pat::Ident(ident) => ident.ident.clone(),
                    _ => return None,
                };
                let optional = matches!(typed.ty.as_ref(), Type::Path(path) if path
                    .path
                    .segments
                    .last()
                    .is_some_and(|segment| segment.ident == "Option"));
                Some((name, (*typed.ty).clone(), optional))
            }
        })
        .collect()
}

fn returns_result(method: &syn::ImplItemFn) -> bool {
    match &method.sig.output {
        ReturnType::Default => false,
        ReturnType::Type(_, ty) => {
            let rendered = quote!(#ty).to_string().replace(' ', "");
            rendered.starts_with("Result<") || rendered.starts_with("laravel::Result<")
        }
    }
}

/// The parameters an action reads, as one expression per declared argument.
fn argument_reads(method: &Method, params: TokenStream2) -> impl Iterator<Item = TokenStream2> + use<> {
    method
        .parameters()
        .into_iter()
        .enumerate()
        .map(move |(index, (parameter, ty, optional))| {
            let parameter_name = parameter.to_string();
            let params = params.clone();

            // An action that asks for the component's context gets it instead of a wire parameter,
            // so it can dispatch an event, redirect, or skip its render.
            let rendered = quote!(#ty).to_string();
            if rendered.contains("ComponentContext") {
                return if rendered.contains("mut") {
                    quote!(context)
                } else {
                    quote!(&*context)
                };
            }

            match optional.then(|| optional_inner(&ty)).flatten() {
                Some(inner) => quote! {{
                    let value: ::core::option::Option<#inner> = #params.optional(&#parameter_name, #index)?;
                    value
                }},
                None => quote! {{
                    let value: #ty = #params.arg(&#parameter_name, #index)?;
                    value
                }},
            }
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// The `T` of an `Option<T>`.
fn optional_inner(ty: &Type) -> Option<Type> {
    let Type::Path(path) = ty else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    arguments.args.iter().find_map(|argument| match argument {
        syn::GenericArgument::Type(ty) => Some(ty.clone()),
        _ => None,
    })
}

fn generate_component(item: &ItemImpl, options: &ClassOptions) -> syn::Result<TokenStream2> {
    let self_ty = &item.self_ty;
    let mut methods = Vec::new();
    let mut computed: Vec<Method> = Vec::new();
    let mut lifecycle: Vec<String> = Vec::new();

    for entry in &item.items {
        let ImplItem::Fn(method) = entry else {
            continue;
        };
        // A hand-written `authorize` is never called: the generated impl defines the trait's, from
        // the per-action policies. Refuse it here, where the mistake is, instead of at runtime —
        // and before the visibility filter, so a private one is refused too.
        if method.sig.ident == "authorize" {
            return Err(syn::Error::new(
                method.sig.ident.span(),
                "`authorize` is generated from the actions' policies: declare a policy with \
                 `#[livewire(authorize(path::to::policy))]` on the action it guards",
            ));
        }

        if !matches!(method.vis, syn::Visibility::Public(_)) {
            continue;
        }

        let name = method.sig.ident.clone();
        let mut parsed = Method {
            name: name.clone(),
            item: method.clone(),
            listener: None,
            renderless: false,
            json: false,
            asynchronous: false,
            authorize: None,
            computed: false,
            computed_persist: false,
            computed_cache: false,
            computed_seconds: 3600,
            computed_key: None,
            computed_tags: Vec::new(),
        };

        for attribute in &method.attrs {
            if !attribute.path().is_ident("livewire") {
                continue;
            }

            attribute.parse_nested_meta(|meta| {
                if meta.path.is_ident("renderless") {
                    parsed.renderless = true;
                    return Ok(());
                }
                if meta.path.is_ident("json") {
                    parsed.json = true;
                    return Ok(());
                }
                if meta.path.is_ident("async") {
                    parsed.asynchronous = true;
                    return Ok(());
                }
                if meta.path.is_ident("on") {
                    let value: LitStr = meta.value()?.parse()?;
                    parsed.listener = Some(value.value());
                    return Ok(());
                }
                if meta.path.is_ident("authorize") {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    parsed.authorize = Some(content.parse()?);
                    return Ok(());
                }
                if meta.path.is_ident("computed") {
                    parsed.computed = true;
                    if meta.input.peek(syn::token::Paren) {
                        meta.parse_nested_meta(|option| {
                            if option.path.is_ident("persist") {
                                parsed.computed_persist = computed_flag(&option)?;
                            } else if option.path.is_ident("cache") {
                                parsed.computed_cache = computed_flag(&option)?;
                            } else if option.path.is_ident("seconds") {
                                let seconds: syn::LitInt = option.value()?.parse()?;
                                parsed.computed_seconds = seconds.base10_parse()?;
                            } else if option.path.is_ident("key") {
                                let key: LitStr = option.value()?.parse()?;
                                parsed.computed_key = Some(key.value());
                            } else if option.path.is_ident("tags") {
                                let content;
                                syn::parenthesized!(content in option.input);
                                let tags: Punctuated<LitStr, Token![,]> = Punctuated::parse_terminated(&content)?;
                                parsed.computed_tags = tags.iter().map(|tag| tag.value()).collect();
                            } else {
                                return Err(option.error(
                                    "unknown `computed(..)` option: expected persist, cache, seconds, key, or tags",
                                ));
                            }
                            Ok(())
                        })?;
                    }
                    return Ok(());
                }
                Err(meta.error(
                    "unknown `#[livewire(..)]` method option: expected on = \"event\", renderless, \
                     json, async, or authorize(..)",
                ))
            })?;
        }

        let name_text = name.to_string();
        if is_lifecycle(&name_text) {
            lifecycle.push(name_text);
        } else if parsed.computed {
            computed.push(parsed);
        } else {
            methods.push(parsed);
        }
    }

    let has = |name: &str| lifecycle.iter().any(|lifecycle| lifecycle == name);

    let mut hooks = Vec::new();

    if has("boot") {
        hooks.push(quote! {
            fn boot(&mut self) -> ::livewire::component::Result<()> {
                self.boot()
            }
        });
    }

    let mount_call = if has("mount") {
        let mount_item = item.items.iter().find_map(|entry| match entry {
            ImplItem::Fn(method) if method.sig.ident == "mount" => Some(method),
            _ => None,
        });
        let probe = Method {
            name: format_ident!("mount"),
            item: mount_item.cloned().unwrap_or_else(|| {
                syn::parse_quote! {
                    fn mount(&mut self) {}
                }
            }),
            listener: None,
            renderless: false,
            json: false,
            asynchronous: false,
            authorize: None,
            computed: false,
            computed_persist: false,
            computed_cache: false,
            computed_seconds: 3600,
            computed_key: None,
            computed_tags: Vec::new(),
        };
        let arguments = argument_reads(&probe, quote!(params)).collect::<Vec<_>>();
        let call = quote!(self.mount(#(#arguments),*));

        if mount_item.is_some_and(returns_result) {
            quote!(#call?;)
        } else {
            quote!({ #call; })
        }
    } else {
        quote!()
    };

    let mount = quote! {
        fn mount(
            &mut self,
            params: ::livewire::component::Params,
            context: &mut ::livewire::component::ComponentContext,
        ) -> ::livewire::component::Result<()> {
            let _ = context;

            {
                let mut known = ::livewire::__private::serde_json::Map::new();
                if let ::livewire::component::Params::Named(named) = &params {
                    let fields = <Self as ::livewire::component::LivewireState>::wire_fields();
                    for (key, value) in named {
                        let camel = ::livewire::component::camel_case(key);
                        if fields.iter().any(|field| field.name == camel && !field.locked) {
                            known.insert(camel, value.clone());
                        }
                    }
                }
                <Self as ::livewire::component::LivewireState>::hydrate_fields(self, &known)?;
            }

            #mount_call

            ::core::result::Result::Ok(())
        }
    };

    if has("initialize") {
        hooks.push(quote! {
            fn initialize(
                &mut self,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.initialize(context)
            }
        });
    }
    if has("booted") {
        hooks.push(quote! {
            fn booted(&mut self) -> ::livewire::component::Result<()> {
                self.booted()
            }
        });
    }
    if has("hydrate") {
        hooks.push(quote! {
            fn hydrate(
                &mut self,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.hydrate(context)
            }
        });
    }
    if has("render") {
        hooks.push(quote! {
            fn render(&self) -> ::livewire::component::Result<::livewire::component::ComponentView> {
                self.render()
            }
        });
    }
    if has("dehydrate") {
        hooks.push(quote! {
            fn dehydrate(
                &mut self,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.dehydrate(context)
            }
        });
    }
    if has("destroy") {
        hooks.push(quote! {
            fn destroy(&mut self) {
                self.destroy();
            }
        });
    }
    if has("updating") {
        hooks.push(quote! {
            fn updating(
                &mut self,
                property: &str,
                value: &::livewire::__private::serde_json::Value,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.updating(property, value, context)
            }
        });
    }
    if has("updated") {
        hooks.push(quote! {
            fn updated(
                &mut self,
                property: &str,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.updated(property, context)
            }
        });
    }
    if has("exception") {
        hooks.push(quote! {
            fn exception(
                &mut self,
                error: &::livewire::error::LivewireError,
                context: &mut ::livewire::component::ComponentContext,
            ) {
                self.exception(error, context);
            }
        });
    }
    if has("release_token") {
        hooks.push(quote! {
            fn release_token(&self) -> &'static str {
                self.release_token()
            }
        });
    }
    if has("listeners") {
        hooks.push(quote! {
            fn listeners(&self) -> &'static [::livewire::component::Listener] {
                self.listeners()
            }
        });
    }
    if has("dispatches") {
        hooks.push(quote! {
            fn dispatches(&self) -> &'static [::livewire::component::Listener] {
                self.dispatches()
            }
        });
    }

    let arms = methods.iter().map(action_arm);

    let declared_listeners = methods.iter().filter_map(|method| {
        let event = method.listener.as_ref()?;
        let name = method.name.to_string();
        Some(quote!(::livewire::component::Listener {
            event: #event,
            method: ::core::option::Option::Some(#name),
        }))
    });
    let listeners = if methods.iter().any(|method| method.listener.is_some()) {
        quote! {
            fn listeners(&self) -> &'static [::livewire::component::Listener] {
                &[#(#declared_listeners),*]
            }
        }
    } else {
        quote!()
    };

    let authorize_arms = methods.iter().filter_map(|method| {
        let name = method.name.to_string();
        match method.authorize.as_ref()? {
            Authorize::Policy(policy) => Some(quote! {
                #name => #policy(self).await.map_err(|error| {
                    ::livewire::error::LivewireError::PolicyFailed {
                        method: ::std::string::String::from(#name),
                        message: error.to_string(),
                    }
                }),
            }),
            Authorize::Gate(gate) => Some(quote! {
                #name => ::livewire::gates::allows(context, #gate).await,
            }),
        }
    });

    let authorize = quote! {
        async fn authorize(
            &mut self,
            method: &str,
            context: &::livewire::component::ComponentContext,
        ) -> ::livewire::component::Result<bool> {
            let _ = context;

            match method {
                #(#authorize_arms)*
                _ => ::core::result::Result::Ok(true),
            }
        }
    };

    let computed_values = computed.iter().map(|method| {
        let name = method.name.to_string();
        let identifier = &method.name;

        quote! {
            {
                let value = match ::livewire::context::LivewireRequest::current()
                    .and_then(|request| request.computed(id, #name))
                {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => {
                        let value = ::livewire::component::to_wire(&self.#identifier());
                        if let ::core::option::Option::Some(request) = ::livewire::context::LivewireRequest::current() {
                            request.set_computed(id, #name, value.clone());
                            request.mark_computed_fresh(id, #name);
                        }
                        value
                    }
                };
                values.insert(::std::string::String::from(#name), value);
            }
        }
    });

    let computed_impl = if computed.is_empty() {
        quote!()
    } else {
        quote! {
            fn computed_values(
                &self,
                id: &str,
            ) -> ::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value> {
                let mut values = ::livewire::__private::serde_json::Map::new();
                #(#computed_values)*
                values
            }
        }
    };

    // A computed property that caches reads its stored value before the render and writes the
    // value the render calculated. `persist` keys by the component instance, `cache` by the
    // component name, as upstream does; an explicit `key` overrides both.
    let cached: Vec<&Method> = computed
        .iter()
        .filter(|method| method.computed_cache || method.computed_persist)
        .collect();

    let resolve_arms = cached.iter().map(|method| {
        let name = method.name.to_string();
        let key = computed_key(method);
        let tags: Vec<LitStr> = method
            .computed_tags
            .iter()
            .map(|tag| LitStr::new(tag, method.name.span()))
            .collect();
        quote! {
            {
                let base = #key;
                let key = ::livewire::computed::key(&base, &[#(#tags),*])
                    .await
                    .map_err(|error| {
                        ::livewire::error::LivewireError::Database { message: error.to_string() }
                    })?;
                match ::laravel::cache::get::<::livewire::__private::serde_json::Value>(&key).await {
                    ::core::result::Result::Ok(::core::option::Option::Some(value)) => {
                        if let ::core::option::Option::Some(request) = ::livewire::context::LivewireRequest::current() {
                            request.set_computed(&context.id, #name, value);
                        }
                    }
                    ::core::result::Result::Ok(::core::option::Option::None) => {}
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(::livewire::error::LivewireError::Database {
                            message: error.to_string(),
                        });
                    }
                }
            }
        }
    });

    let persist_arms = cached.iter().map(|method| {
        let name = method.name.to_string();
        let key = computed_key(method);
        let seconds = method.computed_seconds;
        let tags: Vec<LitStr> = method
            .computed_tags
            .iter()
            .map(|tag| LitStr::new(tag, method.name.span()))
            .collect();
        quote! {
            {
                let request = ::livewire::context::LivewireRequest::current();
                if let ::core::option::Option::Some(value) = request
                    .as_ref()
                    .filter(|request| request.computed_is_fresh(&context.id, #name))
                    .and_then(|request| request.computed(&context.id, #name))
                {
                    let base = #key;
                    let key = ::livewire::computed::key(&base, &[#(#tags),*])
                        .await
                        .map_err(|error| {
                            ::livewire::error::LivewireError::Database { message: error.to_string() }
                        })?;
                    let ttl = ::laravel::time::Span::new().seconds(#seconds as i64);
                    ::laravel::cache::put(&key, &value, ttl).await.map_err(|error| {
                        ::livewire::error::LivewireError::Database { message: error.to_string() }
                    })?;
                }
            }
        }
    });

    let async_state = if cached.is_empty() {
        quote!()
    } else {
        quote! {
            async fn resolve_state(
                &mut self,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                #(#resolve_arms)*
                ::core::result::Result::Ok(())
            }

            async fn persist_state(
                &mut self,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                #(#persist_arms)*
                ::core::result::Result::Ok(())
            }
        }
    };

    let json_methods: Vec<String> = methods
        .iter()
        .filter(|method| method.json)
        .map(|method| method.name.to_string())
        .collect();
    let async_methods = methods
        .iter()
        .filter(|method| method.asynchronous)
        .map(|method| method.name.to_string());

    let layout = match &options.layout {
        None => quote!(::core::option::Option::None),
        Some(layout) => quote!(::core::option::Option::Some(#layout)),
    };
    let title = match &options.title {
        None => quote!(::core::option::Option::None),
        Some(title) => quote!(::core::option::Option::Some(#title)),
    };
    let transition = match &options.transition {
        None => quote!(::core::option::Option::None),
        Some(transition) => quote!(::core::option::Option::Some(#transition)),
    };
    let lazy = options.lazy;
    let defer = options.defer;
    let isolate = options.isolate;
    let paginate = options.paginate;
    let pagination = if options.paginate {
        quote! {
            "nextPage" => {
                <Self as ::livewire::WithPagination>::next_page(self).await?;
                ::core::result::Result::Ok(::core::option::Option::None)
            }
            "previousPage" => {
                <Self as ::livewire::WithPagination>::previous_page(self).await?;
                ::core::result::Result::Ok(::core::option::Option::None)
            }
            "resetPage" => {
                <Self as ::livewire::WithPagination>::reset_page(self).await?;
                ::core::result::Result::Ok(::core::option::Option::None)
            }
            "gotoPage" => {
                let page: i64 = call.params.arg("page", 0)?;
                <Self as ::livewire::WithPagination>::goto_page(self, page).await?;
                ::core::result::Result::Ok(::core::option::Option::None)
            }
        }
    } else {
        quote!()
    };

    // The component's own implementation stays, minus the helper attributes this macro consumed:
    // Rust has no helper attributes of its own for an attribute macro.
    let mut original = item.clone();
    for entry in &mut original.items {
        if let ImplItem::Fn(method) = entry {
            method.attrs.retain(|attribute| !attribute.path().is_ident("livewire"));
        }
    }

    Ok(quote! {
        #original

        #[::livewire::__private::async_trait]
        impl ::livewire::component::Component for #self_ty {
            #mount
            #computed_impl

            async fn hydrate_models(
                &mut self,
                _context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.resolve_model_refs().await
            }

            async fn hydrate_legacy_models(
                &mut self,
                data: &::livewire::__private::serde_json::Map<::std::string::String, ::livewire::__private::serde_json::Value>,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<()> {
                self.resolve_legacy_models(data, context).await
            }
            #async_state
            #(#hooks)*
            #listeners
            #authorize

            async fn call(
                &mut self,
                call: ::livewire::component::Call,
                context: &mut ::livewire::component::ComponentContext,
            ) -> ::livewire::component::Result<::core::option::Option<::livewire::__private::serde_json::Value>> {
                match call.method.as_str() {
                    #(#arms)*
                    #pagination
                    "$refresh" | "$commit" | "$sync" | "__dispatch" | "__lazyLoad" | "__lazyLoadIsland" => ::core::result::Result::Ok(::core::option::Option::None),
                    "$set" => {
                        let property: ::std::string::String = call.params.arg("property", 0)?;
                        let value: ::livewire::__private::serde_json::Value = call.params.arg("value", 1)?;
                        <Self as ::livewire::component::LivewireState>::set_field(self, &property, value)?;
                        ::core::result::Result::Ok(::core::option::Option::None)
                    }
                    other => ::core::result::Result::Err(::livewire::error::LivewireError::MethodNotFound {
                        method: ::std::string::String::from(other),
                    }),
                }
            }

            fn action_result_kind(&self, method: &str) -> ::livewire::component::ActionResultKind {
                match method {
                    #(#json_methods => ::livewire::component::ActionResultKind::Json,)*
                    _ => ::livewire::component::ActionResultKind::Ignored,
                }
            }

            fn json_methods(&self) -> &'static [&'static str] {
                &[#(#json_methods),*]
            }

            fn class_options(&self) -> ::livewire::component::ClassOptions {
                ::livewire::component::ClassOptions {
                    layout: #layout,
                    title: #title,
                    paginate: #paginate,
                    transition: #transition,
                    lazy: #lazy,
                    defer: #defer,
                    isolate: #isolate,
                }
            }

            fn async_methods(&self) -> &'static [&'static str] {
                &[#(#async_methods),*]
            }
        }
    })
}

/// Reads a `computed` flag, which is `persist` or `persist = true`.
fn computed_flag(option: &syn::meta::ParseNestedMeta<'_>) -> syn::Result<bool> {
    if option.input.peek(Token![=]) {
        let value: syn::LitBool = option.value()?.parse()?;
        Ok(value.value())
    } else {
        Ok(true)
    }
}

/// The cache key a computed property's stored value uses.
fn computed_key(method: &Method) -> TokenStream2 {
    if let Some(key) = &method.computed_key {
        return quote!(::std::string::String::from(#key));
    }

    let name = method.name.to_string();
    if method.computed_persist {
        quote!(::std::format!("lw_computed.{}.{}", context.id, #name))
    } else {
        quote!(::std::format!(
            "lw_computed.{}.{}",
            <Self as ::livewire::component::LivewireState>::component_name(),
            #name
        ))
    }
}

/// The method names the trait implements, which an inherent method may also define: the inherent
/// method wins in method-call syntax, so the generated forwarding calls the component's own.
fn is_lifecycle(name: &str) -> bool {
    matches!(
        name,
        "boot"
            | "initialize"
            | "mount"
            | "booted"
            | "hydrate"
            | "render"
            | "dehydrate"
            | "destroy"
            | "updating"
            | "updated"
            | "resolve_state"
            | "persist_state"
            | "release_token"
            | "listeners"
            | "dispatches"
            | "exception"
    )
}

/// Generates one dispatch arm: decode the declared parameters, call the method, and record what it
/// returned.
fn action_arm(method: &Method) -> TokenStream2 {
    let name = method.name.to_string();
    let identifier = &method.name;
    let arguments = argument_reads(method, quote!(call.params)).collect::<Vec<_>>();
    // An `async fn` action is awaited here: a dropped future would answer the browser while the
    // action's body never ran.
    let invocation = if method.item.sig.asyncness.is_some() {
        quote!(self.#identifier(#(#arguments),*).await)
    } else {
        quote!(self.#identifier(#(#arguments),*))
    };

    let mut flags = Vec::new();
    if method.renderless {
        flags.push(quote! {
            context.add_effect("skipRender", ::livewire::__private::serde_json::Value::Bool(true));
        });
    }
    if method.json {
        // The snapshot's `json` list tells the browser how to answer; the render is skipped either
        // way, as upstream's `BaseJson` does.
        flags.push(quote! {
            context.add_effect("skipRender", ::livewire::__private::serde_json::Value::Bool(true));
        });
    }

    let body = match (method.returns_result(), method.returns_value()) {
        (true, true) => quote! {
            let value = #invocation?;
            ::core::result::Result::Ok(::core::option::Option::Some(
                ::livewire::__private::serde_json::to_value(value)
                    .unwrap_or(::livewire::__private::serde_json::Value::Null),
            ))
        },
        (true, false) => quote! {
            #invocation?;
            ::core::result::Result::Ok(::core::option::Option::None)
        },
        (false, true) => quote! {
            let value = #invocation;
            ::core::result::Result::Ok(::core::option::Option::Some(
                ::livewire::__private::serde_json::to_value(value)
                    .unwrap_or(::livewire::__private::serde_json::Value::Null),
            ))
        },
        (false, false) => quote! {
            #invocation;
            ::core::result::Result::Ok(::core::option::Option::None)
        },
    };

    quote! {
        #name => {
            #(#flags)*
            #body
        }
    }
}
