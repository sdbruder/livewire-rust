//! The agent instructions `livewire:ai` publishes: a livewire-owned `AGENTS-livewire.md`, a skill,
//! and a marked pointer merged into an existing `AGENTS.md`.
//!
//! None of it is served from the application. The skill carries the patterns a component author
//! needs; `AGENTS-livewire.md` holds the same rules for a harness that reads an `AGENTS.md`.

/// The `AGENTS-livewire.md` content, written at the project root.
pub const AGENTS: &str = include_str!("../resources/ai/AGENTS-livewire.md");

/// The skill content, written under `.omp/skills/` and `.claude/skills/`.
pub const SKILL: &str = include_str!("../resources/ai/SKILL.md");

/// The marker that opens the section merged into an existing `AGENTS.md`.
pub const MARKER: &str = "<!-- livewire-rust:start -->";

/// The section `livewire:ai` merges into an existing `AGENTS.md`, never replacing the file.
pub const POINTER: &str = "\
<!-- livewire-rust:start -->
## Livewire for Rust

This project uses `livewire-rust`. Read `AGENTS-livewire.md` before writing a component; the
project skill at `.omp/skills/livewire-rust/SKILL.md` carries the same rules.
Docs: https://livewirerust.com/ — recipes: https://livewirerust.com/recipes.html
<!-- livewire-rust:end -->
";
