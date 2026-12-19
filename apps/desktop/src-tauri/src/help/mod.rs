//! In-app help assistant (`odd/tasks/in-app-help-assistant.md`): a chat that
//! answers from the bundled user manual and, when the user opts in, from a
//! scrubbed diagnostic snapshot, on the user's own OpenRouter key.

pub(crate) mod agent_llm;
pub(crate) mod clock;
pub(crate) mod commands;
pub(crate) mod diagnostics;
pub(crate) mod faq;
pub(crate) mod gate;
pub(crate) mod history;
pub(crate) mod index;
pub(crate) mod intent;
pub(crate) mod manual;
pub(crate) mod manual_tool;
pub(crate) mod mcp_bridge;
pub(crate) mod navegador_tool;
pub(crate) mod outcome;
pub(crate) mod prompt;
pub(crate) mod screenmap;
pub(crate) mod settings;
pub(crate) mod smalltalk;
pub(crate) mod text;
pub(crate) mod ui_open_tool;
pub(crate) mod web_tools;
