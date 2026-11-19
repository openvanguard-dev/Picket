//! The config section of `picket doctor`.

use std::fmt::Write as _;
use std::path::Path;

use super::hooks::{self, HookSpec};
use super::json::Json;
use super::{Agent, picket_bin, read_config};

const AUTO_MODE_WARNING: &str = "Permission prompts rarely appear in auto mode, so Picket will mostly show questions and task updates";

/// Read-only tools whose blanket allow rules do not hide meaningful prompts.
const READ_ONLY_TOOLS: &[&str] = &[
    "Read",
    "Glob",
    "Grep",
    "LS",
    "NotebookRead",
    "TodoWrite",
    "WebSearch",
];

/// Plain-text report on the picket binary and each agent's hooks config.
/// Prints setting names, modes and rule patterns only, never values such as `env`.
pub fn doctor_report() -> String {
    let bin = picket_bin().map_err(|e| e.to_string());
    let claude = Agent::Claude.default_path().map_err(|e| e.to_string());
    let codex = Agent::Codex.default_path().map_err(|e| e.to_string());
    report(
        bin,
        claude.as_deref().map_err(String::clone),
        codex.as_deref().map_err(String::clone),
    )
}

/// The testable core of [`doctor_report`].
pub(super) fn report(
    bin: Result<String, String>,
    claude: Result<&Path, String>,
    codex: Result<&Path, String>,
) -> String {
    let mut out = String::new();
    let bin = match bin {
        Ok(b) => {
            let _ = writeln!(out, "picket binary: {b}");
            b
        }
        Err(e) => {
            let _ = writeln!(out, "picket binary: unknown ({e})");
            String::new()
        }
    };

    match claude {
        Ok(path) => claude_section(&mut out, path, &bin),
        Err(e) => {
            let _ = writeln!(out, "claude settings: unknown ({e})");
        }
    }
    match codex {
        Ok(path) => codex_section(&mut out, path, &bin),
        Err(e) => {
            let _ = writeln!(out, "codex hooks file: unknown ({e})");
        }
    }
    out
}

fn claude_section(out: &mut String, path: &Path, bin: &str) {
    let _ = writeln!(out, "claude settings: {}", path.display());
    let settings = match read_config(path) {
        Ok(Some((_, json))) => json,
        Ok(None) => {
            let _ = writeln!(
                out,
                "claude hooks: not installed (settings file missing); run `picket install claude`"
            );
            return;
        }
        Err(e) => {
            let _ = writeln!(out, "claude hooks: cannot check ({e:#})");
            return;
        }
    };

    hooks_status(out, "claude", &settings, hooks::CLAUDE, bin);

    let permissions = settings.get("permissions");
    match permissions.and_then(|p| p.get("defaultMode")) {
        Some(Json::String(mode)) => {
            let _ = writeln!(out, "claude permissions.defaultMode: {mode}");
            if mode == "auto" || mode == "bypassPermissions" {
                let _ = writeln!(out, "warning: {AUTO_MODE_WARNING}");
            }
        }
        Some(_) => {
            let _ = writeln!(out, "claude permissions.defaultMode: (not a string)");
        }
        None => {
            let _ = writeln!(out, "claude permissions.defaultMode: not set (default)");
        }
    }

    let broad: Vec<&str> = permissions
        .and_then(|p| p.get("allow"))
        .and_then(Json::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(Json::as_str)
        .filter(|r| is_broad_rule(r))
        .collect();
    if !broad.is_empty() {
        let _ = writeln!(
            out,
            "warning: broad allow rules skip permission prompts, so Picket will not see them: {}",
            broad.join(", ")
        );
    }
}

fn codex_section(out: &mut String, path: &Path, bin: &str) {
    match read_config(path) {
        Ok(Some((_, json))) => {
            let _ = writeln!(out, "codex hooks file: {} (present)", path.display());
            if hooks_status(out, "codex", &json, hooks::CODEX, bin) {
                let _ = writeln!(
                    out,
                    "note: Codex runs new or changed hooks only after you trust them with /hooks"
                );
            }
        }
        Ok(None) => {
            let _ = writeln!(out, "codex hooks file: {} (missing)", path.display());
        }
        Err(e) => {
            let _ = writeln!(
                out,
                "codex hooks file: {} (unreadable: {e:#})",
                path.display()
            );
        }
    }
}

/// Writes the install status line(s). Returns whether any Picket hook is installed.
fn hooks_status(out: &mut String, agent: &str, root: &Json, specs: &[HookSpec], bin: &str) -> bool {
    let status = hooks::status(root, agent, specs, bin);
    let any = status.missing.len() < specs.len();
    if status.missing.is_empty() {
        let _ = writeln!(out, "{agent} hooks: installed ({} entries)", specs.len());
    } else if any {
        let missing: Vec<String> = status.missing.iter().map(hooks::label).collect();
        let _ = writeln!(
            out,
            "{agent} hooks: partially installed, missing: {}; run `picket install {agent}`",
            missing.join(", ")
        );
    } else {
        let _ = writeln!(
            out,
            "{agent} hooks: not installed; run `picket install {agent}`"
        );
    }
    for c in &status.foreign_commands {
        let _ = writeln!(
            out,
            "warning: {agent} hook does not run this picket binary: {c}; run `picket install {agent}` to update"
        );
    }
    any
}

/// True for allow rules that pre-approve a whole non-read-only tool, such as `Bash`,
/// `Bash(*)` or `*`.
fn is_broad_rule(rule: &str) -> bool {
    let rule = rule.trim();
    let (tool, spec) = match rule.split_once('(') {
        Some((tool, rest)) => (tool, Some(rest.trim_end_matches(')').trim())),
        None => (rule, None),
    };
    if READ_ONLY_TOOLS.contains(&tool) {
        return false;
    }
    match spec {
        None => true,
        Some(s) => matches!(s, "" | "*" | "**" | ":*" | "*:*"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broad_rules() {
        assert!(is_broad_rule("Bash(*)"));
        assert!(is_broad_rule("Bash"));
        assert!(is_broad_rule("*"));
        assert!(is_broad_rule("Edit(**)"));
        assert!(!is_broad_rule("Bash(npm run test:*)"));
        assert!(!is_broad_rule("Read"));
        assert!(!is_broad_rule("Read(*)"));
    }
}
