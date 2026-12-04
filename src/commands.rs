//! The console commands the package registers, starting with `make:livewire`.
//!
//! The generator writes Rust, not PHP: a component is a module whose struct derives
//! `LivewireComponent` and whose implementation carries `#[livewire::component]`. The view is either
//! inline in the module or a sibling `.livewire` template.

#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use laravel::config::Section;
use laravel::console::{Console, clap};

use crate::config::{ComponentKind, LivewireConfig};
use crate::registry::normalize_name;

/// Creates a component module, and the view it renders.
#[derive(Debug, clap::Parser)]
#[command(name = "make:livewire", about = "Create a Livewire component and its view")]
pub struct MakeLivewire {
    /// The component's name, such as `counter`, `pages.counter`, or `pages::counter`.
    pub name: String,

    /// Write a module whose view it declares itself, as `--class` does.
    #[arg(long, conflicts_with_all = ["sfc", "inline"])]
    pub class: bool,

    /// Write one module that carries its markup, the default.
    #[arg(long, conflicts_with_all = ["mfc", "class", "inline"])]
    pub sfc: bool,

    /// Write a module beside a `.livewire` view.
    #[arg(long, conflicts_with_all = ["sfc", "class", "inline"])]
    pub mfc: bool,

    /// Write a module whose view is inline, as `--sfc` does.
    #[arg(long, conflicts_with_all = ["mfc", "class", "sfc"])]
    pub inline: bool,

    /// Also write an empty `.js` module for the component.
    #[arg(long)]
    pub js: bool,

    /// Also write an empty `.css` module for the component.
    #[arg(long)]
    pub css: bool,

    /// Also write a test file for the component.
    #[arg(long)]
    pub test: bool,

    /// Replace files that already exist.
    #[arg(long)]
    pub force: bool,

    /// Write into this directory instead of the application's own.
    #[arg(long)]
    pub path: Option<PathBuf>,
}

/// Creates a component, called by the `livewire:make` alias.
///
/// It takes the same options as [`MakeLivewire`], which it forwards to.
#[derive(Debug, clap::Parser)]
#[command(name = "livewire:make", about = "Create a Livewire component and its view")]
pub struct LivewireMake {
    /// The component's name, such as `counter`, `pages.counter`, or `pages::counter`.
    pub name: String,

    /// Write a module whose view it declares itself, as `--class` does.
    #[arg(long, conflicts_with_all = ["sfc", "inline"])]
    pub class: bool,

    /// Write one module that carries its markup, the default.
    #[arg(long, conflicts_with_all = ["mfc", "class", "inline"])]
    pub sfc: bool,

    /// Write a module beside a `.livewire` view.
    #[arg(long, conflicts_with_all = ["sfc", "class", "inline"])]
    pub mfc: bool,

    /// Write a module whose view is inline, as `--sfc` does.
    #[arg(long, conflicts_with_all = ["mfc", "class", "sfc"])]
    pub inline: bool,

    /// Also write an empty `.js` module for the component.
    #[arg(long)]
    pub js: bool,

    /// Also write an empty `.css` module for the component.
    #[arg(long)]
    pub css: bool,

    /// Also write a test file for the component.
    #[arg(long)]
    pub test: bool,

    /// Replace files that already exist.
    #[arg(long)]
    pub force: bool,

    /// Write into this directory instead of the application's own.
    #[arg(long)]
    pub path: Option<PathBuf>,
}

/// Prints the Livewire configuration the application resolved.
#[derive(Debug, clap::Parser)]
#[command(name = "livewire:config", about = "Show the resolved Livewire configuration")]
pub struct LivewireConfigCommand;

#[laravel::console::command]
impl MakeLivewire {
    async fn handle(self, console: &mut Console, config: Section<LivewireConfig>) -> laravel::Result<()> {
        let kind = if self.inline {
            ComponentKind::Sfc
        } else if self.class {
            ComponentKind::Class
        } else if self.mfc {
            ComponentKind::Mfc
        } else if self.sfc {
            ComponentKind::Sfc
        } else {
            config.make_command.kind
        };

        let options = Options {
            kind,
            js: self.js || config.make_command.js,
            css: self.css || config.make_command.css,
            test: self.test || config.make_command.test,
            base: self.path.clone(),
        };

        let plan = plan(&self.name, &options, &config)?;
        let written = write(&plan, self.force)?;

        for path in &written {
            console.line(format!("created {}", path.display()));
        }

        Ok(())
    }
}

#[laravel::console::command]
impl LivewireMake {
    async fn handle(self, console: &mut Console, config: Section<LivewireConfig>) -> laravel::Result<()> {
        let command = MakeLivewire {
            name: self.name,
            class: self.class,
            sfc: self.sfc,
            mfc: self.mfc,
            inline: self.inline,
            js: self.js,
            css: self.css,
            test: self.test,
            force: self.force,
            path: self.path,
        };

        MakeLivewire::handle(command, console, config).await
    }
}

#[laravel::console::command]
impl LivewireConfigCommand {
    async fn handle(self, console: &mut Console, config: Section<LivewireConfig>) -> laravel::Result<()> {
        console.line(format!("{config:#?}"));

        Ok(())
    }
}

/// What the generator should write.
#[derive(Debug, Clone)]
pub struct Options {
    /// The component kind to write.
    pub kind: ComponentKind,
    /// Whether to write a `.js` module.
    pub js: bool,
    /// Whether to write a `.css` module.
    pub css: bool,
    /// Whether to write a test file.
    pub test: bool,
    /// The directory to write into, or `None` for the application's.
    pub base: Option<PathBuf>,
}

/// One file the generator writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    /// Where the file goes.
    pub path: PathBuf,
    /// What it holds.
    pub contents: String,
}

/// The files `name` needs, and their contents.
///
/// # Errors
///
/// Fails when the name is not a valid component name.
pub fn plan(name: &str, options: &Options, config: &LivewireConfig) -> laravel::Result<Vec<Planned>> {
    let name = normalize_name(name).map_err(|error| laravel::Error::msg(error.to_string()))?;

    let parts: Vec<&str> = name.split(['.', ':']).filter(|part| !part.is_empty()).collect();
    let Some(leaf) = parts.last() else {
        return Err(laravel::Error::msg("the component name is empty"));
    };

    let struct_name = pascal_case(leaf);
    let kebab = kebab_case(leaf);
    let dotted = parts.join(".");
    let relative: PathBuf = parts.iter().collect();

    let base = options.base.clone();
    let root = |path: &str| -> PathBuf {
        match &base {
            Some(base) => base.join(path),
            None => PathBuf::from(path),
        }
    };

    let component_path = root(&config.component_path).join(&relative).with_extension("rs");
    let view_path = root(&config.view_path).join(&relative).with_extension("livewire");

    let inline = matches!(options.kind, ComponentKind::Sfc);
    let module = if inline {
        module_source(&struct_name, &kebab, &format!("<div>\n    <h2>{struct_name}</h2>\n</div>"), None)
    } else {
        module_source(&struct_name, &kebab, "", Some(&dotted))
    };

    let mut files = vec![Planned {
        path: component_path,
        contents: module,
    }];

    if !inline {
        files.push(Planned {
            path: view_path.clone(),
            contents: format!("<div>\n    <h2>{struct_name}</h2>\n</div>\n"),
        });
    }

    if options.js {
        files.push(Planned {
            path: view_path.with_extension("js"),
            contents: format!("// The `{kebab}` component's browser module.\n"),
        });
    }

    if options.css {
        files.push(Planned {
            path: view_path.with_extension("css"),
            contents: format!("/* The `{kebab}` component's styles. */\n"),
        });
    }

    if options.test {
        files.push(Planned {
            path: root("tests").join(format!("{kebab}.rs")),
            contents: format!(
                "//! Tests for the `{kebab}` component.\n\nuse laravel::testing::prelude::*;\n\n#[laravel::test]\nasync fn the_{snake}_component_renders(app: Application) {{\n    app.get(\"/{kebab}\").await.assert_ok();\n}}\n",
                snake = snake_case(leaf),
            ),
        });
    }

    Ok(files)
}

/// Writes the planned files, refusing to replace one that exists unless `force` is set.
///
/// # Errors
///
/// Fails when a file exists and `force` is not set, or when a file cannot be written.
pub fn write(plan: &[Planned], force: bool) -> laravel::Result<Vec<PathBuf>> {
    let mut written = Vec::with_capacity(plan.len());

    for file in plan {
        if file.path.exists() && !force {
            return Err(laravel::Error::msg(format!(
                "{} already exists: pass --force to replace it",
                file.path.display()
            )));
        }

        if let Some(parent) = file.path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                laravel::Error::msg(format!("{} can't be created: {error}", parent.display()))
            })?;
        }

        std::fs::write(&file.path, &file.contents).map_err(|error| {
            laravel::Error::msg(format!("{} can't be written: {error}", file.path.display()))
        })?;

        written.push(file.path.clone());
    }

    Ok(written)
}

/// The module a new component starts as.
fn module_source(struct_name: &str, kebab: &str, inline: &str, view: Option<&str>) -> String {
    let view_attribute = match view {
        Some(dotted) => format!("#[livewire(view = \"livewire.{dotted}\")]"),
        None => match inline {
            "" => String::new(),
            markup => {
                let markup = markup.replace('\\', "\\\\").replace('"', "\\\"");
                format!("#[livewire(inline = \"{markup}\")]")
            }
        },
    };

    format!(
        r#"//! The `{kebab}` component.

use livewire::{{LivewireComponent, component}};

/// A component that {kebab}.
#[derive(Default, LivewireComponent)]
{view_attribute}
pub struct {struct_name} {{
    /// The text the component shows.
    pub title: String,
}}

#[component]
impl {struct_name} {{
    /// Runs when the component first appears on the page.
    pub fn mount(&mut self, title: Option<String>) {{
        self.title = title.unwrap_or_else(|| "{struct_name}".to_owned());
    }}
}}
"#
    )
}

/// `postEditor` and `post-editor` both become `PostEditor`.
fn pascal_case(name: &str) -> String {
    name.split(['-', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().collect::<String>() + characters.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// `PostEditor` and `post_editor` both become `post-editor`.
fn kebab_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);

    for (index, character) in name.char_indices() {
        if character.is_uppercase() {
            if index > 0 {
                out.push('-');
            }
            out.extend(character.to_lowercase());
        } else if character == '_' {
            out.push('-');
        } else {
            out.push(character);
        }
    }

    out
}

/// `PostEditor` becomes `post_editor`.
fn snake_case(name: &str) -> String {
    kebab_case(name).replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(kind: ComponentKind) -> Options {
        Options {
            kind,
            js: false,
            css: false,
            test: false,
            base: Some(PathBuf::from("/tmp/app")),
        }
    }

    #[test]
    fn a_single_file_component_carries_its_markup() {
        let config = LivewireConfig::default();
        let plan = plan("counter", &options(ComponentKind::Sfc), &config).expect("a plan");

        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].path, Path::new("/tmp/app/src/livewire/counter.rs"));
        assert!(plan[0].contents.contains("pub struct Counter"));
        assert!(plan[0].contents.contains("#[livewire(inline = \"<div>"));
        assert!(!plan[0].contents.contains("view = "));
    }

    #[test]
    fn a_module_and_view_component_writes_both_files() {
        let config = LivewireConfig::default();
        let plan = plan("pages.counter", &options(ComponentKind::Mfc), &config).expect("a plan");

        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].path, Path::new("/tmp/app/src/livewire/pages/counter.rs"));
        assert!(plan[0].contents.contains("#[livewire(view = \"livewire.pages.counter\")]"));
        assert_eq!(
            plan[1].path,
            Path::new("/tmp/app/resources/views/livewire/pages/counter.livewire")
        );
    }

    #[test]
    fn a_namespace_through_colons_becomes_directories() {
        let config = LivewireConfig::default();
        let plan = plan("pages::counter", &options(ComponentKind::Mfc), &config).expect("a plan");

        assert_eq!(plan[0].path, Path::new("/tmp/app/src/livewire/pages/counter.rs"));
    }

    #[test]
    fn the_module_and_css_and_test_files_follow_the_flags() {
        let config = LivewireConfig::default();
        let mut options = options(ComponentKind::Mfc);
        options.js = true;
        options.css = true;
        options.test = true;

        let plan = plan("post-editor", &options, &config).expect("a plan");

        assert_eq!(plan.len(), 5);
        assert!(plan.iter().any(|file| file.path.ends_with("post-editor.js")));
        assert!(plan.iter().any(|file| file.path.ends_with("post-editor.css")));
        assert!(plan.iter().any(|file| file.path == Path::new("/tmp/app/tests/post-editor.rs")));
        assert!(plan[0].contents.contains("pub struct PostEditor"));
    }

    #[test]
    fn a_name_that_would_escape_the_directory_is_rejected() {
        let config = LivewireConfig::default();

        assert!(plan("../../etc/passwd", &options(ComponentKind::Sfc), &config).is_err());
        assert!(plan("", &options(ComponentKind::Sfc), &config).is_err());
    }

    #[test]
    fn an_existing_file_is_refused_without_force() {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let config = LivewireConfig::default();
        let mut options = options(ComponentKind::Mfc);
        options.base = Some(directory.path().to_path_buf());

        let plan = plan("counter", &options, &config).expect("a plan");
        let written = write(&plan, false).expect("the first write succeeds");
        assert_eq!(written.len(), 2);

        let error = write(&plan, false).expect_err("the second write is refused");
        assert!(error.to_string().contains("--force"));

        write(&plan, true).expect("force replaces it");
    }

    #[test]
    fn every_generated_module_parses_as_rust() {
        let config = LivewireConfig::default();

        for kind in [ComponentKind::Sfc, ComponentKind::Mfc, ComponentKind::Class] {
            let plan = plan("pages.post-editor", &options(kind), &config).expect("a plan");
            let module = &plan[0];

            syn::parse_file(&module.contents).unwrap_or_else(|error| {
                panic!("the {kind} module does not parse: {error}\n{}", module.contents)
            });
        }
    }

    #[test]
    fn the_generated_module_names_the_component_after_its_file() {
        let config = LivewireConfig::default();
        let plan = plan("post-editor", &options(ComponentKind::Sfc), &config).expect("a plan");

        assert!(plan[0].contents.contains("//! The `post-editor` component."));
        assert!(plan[0].contents.contains("pub struct PostEditor"));
        assert!(!plan[0].contents.contains("sergio"));
    }
}
