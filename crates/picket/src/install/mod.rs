// owned by workstream F
//! Placeholder so `main.rs` compiles; workstream F replaces this file wholesale.

use std::path::PathBuf;

/// Install or remove the agent hooks.
#[derive(Debug, Clone, Copy)]
pub enum Action {
    Install,
    Uninstall,
}

/// Not implemented yet (workstream F).
pub fn run(
    action: Action,
    agent: &str,
    _settings: Option<PathBuf>,
    _dry_run: bool,
    _yes: bool,
) -> anyhow::Result<()> {
    anyhow::bail!("{action:?} for {agent} is not implemented yet (workstream F)")
}

/// Not implemented yet (workstream F).
pub fn doctor_report() -> String {
    "install: report not available yet (workstream F)".into()
}
