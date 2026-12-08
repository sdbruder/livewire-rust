//! The agent instructions `livewire:ai` publishes: a short `AGENTS.md` and a skill.
//!
//! Both are written into the application, never served from it. The skill carries the patterns a
//! component author needs; `AGENTS.md` points an agent at it and at the documentation.

/// The `AGENTS.md` content, written at the project root.
pub const AGENTS: &str = include_str!("../resources/ai/AGENTS.md");

/// The skill content, written under `.omp/skills/` and `.claude/skills/`.
pub const SKILL: &str = include_str!("../resources/ai/SKILL.md");
