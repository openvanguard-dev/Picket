//! Adding and removing Picket hook entries in an agent's hooks config.
//!
//! Claude Code (`settings.json`) and Codex (`hooks.json`) share the same shape under a
//! top-level `hooks` key:
//! `{ "<Event>": [ { "matcher": "<pattern>"?, "hooks": [ { "type": "command", "command": "…", "timeout": <s> } ] } ] }`.
//!
//! Picket always adds its own matcher groups and never edits user groups, so uninstall can
//! remove exactly what install added.

use anyhow::{Result, bail};

use super::json::Json;

/// One hook entry Picket installs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookSpec {
    pub event: &'static str,
    /// `None` omits the `matcher` key (matches every occurrence).
    pub matcher: Option<&'static str>,
    /// Hook timeout in seconds.
    pub timeout: u64,
}

const fn spec(event: &'static str, matcher: Option<&'static str>, timeout: u64) -> HookSpec {
    HookSpec {
        event,
        matcher,
        timeout,
    }
}

/// Timeout for non-blocking (notification-only) hooks.
const NON_BLOCKING: u64 = 10;
/// Blocking question hooks hold the terminal (`spec/protocol.md` §5): 130 s. Claude's
/// single `PreToolUse` `*` entry gets this budget so AskUserQuestion can block; the hook
/// returns at once for other tools. One entry avoids firing twice for AskUserQuestion.
const QUESTION: u64 = 130;
/// Permission hooks run beside the live terminal dialog (`spec/protocol.md` §5): 610 s.
const PERMISSION: u64 = 610;

/// Hooks installed for Claude Code.
pub const CLAUDE: &[HookSpec] = &[
    spec("SessionStart", None, NON_BLOCKING),
    spec("SessionEnd", None, NON_BLOCKING),
    spec("UserPromptSubmit", None, NON_BLOCKING),
    spec("Stop", None, NON_BLOCKING),
    spec("Notification", Some(""), NON_BLOCKING),
    spec("PreToolUse", Some("*"), QUESTION),
    spec("PostToolUse", Some("*"), NON_BLOCKING),
    spec("PermissionRequest", Some("*"), PERMISSION),
    // Read-only insight: running subagents (spec/protocol.md §7).
    spec("SubagentStart", None, NON_BLOCKING),
    spec("SubagentStop", None, NON_BLOCKING),
];

/// Hooks installed for Codex. Codex has no `Notification` event and no AskUserQuestion
/// tool, and caps `SessionEnd` hooks at 3 s.
pub const CODEX: &[HookSpec] = &[
    spec("SessionStart", None, NON_BLOCKING),
    spec("SessionEnd", None, 3),
    spec("UserPromptSubmit", None, NON_BLOCKING),
    spec("Stop", None, NON_BLOCKING),
    spec("PreToolUse", Some("*"), NON_BLOCKING),
    spec("PostToolUse", Some("*"), NON_BLOCKING),
    spec("PermissionRequest", Some("*"), PERMISSION),
];

/// Human label for a spec, e.g. `PreToolUse[*]`.
pub fn label(s: &HookSpec) -> String {
    match s.matcher {
        Some(m) if !m.is_empty() => format!("{}[{m}]", s.event),
        _ => s.event.to_owned(),
    }
}

/// The hook command: `"<bin>" hook <agent> <Event>`, with the path double-quoted for the shell.
pub fn command_for(bin: &str, agent: &str, event: &str) -> String {
    let mut quoted = String::with_capacity(bin.len() + 2);
    quoted.push('"');
    for c in bin.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    format!("{quoted} hook {agent} {event}")
}

/// True when `command` is a Picket hook command for `agent`.
pub fn is_picket_command(command: &str, agent: &str) -> bool {
    command.contains(&format!(" hook {agent} ")) && command.to_ascii_lowercase().contains("picket")
}

fn is_picket_handler(handler: &Json, agent: &str) -> bool {
    handler
        .get("command")
        .and_then(Json::as_str)
        .is_some_and(|c| is_picket_command(c, agent))
}

/// Removes every Picket handler for `agent`. Matcher groups, event arrays and the `hooks`
/// object are dropped only when this removal emptied them. Returns whether anything changed.
pub fn remove(root: &mut Json, agent: &str) -> Result<bool> {
    let Json::Object(root_entries) = root else {
        bail!("settings root is not a JSON object");
    };
    let Some(hooks_idx) = root_entries.iter().position(|(k, _)| k == "hooks") else {
        return Ok(false);
    };
    let Json::Object(events) = &mut root_entries[hooks_idx].1 else {
        bail!("`hooks` is not a JSON object");
    };

    let mut changed = false;
    events.retain_mut(|(_, groups)| {
        let Json::Array(groups) = groups else {
            return true;
        };
        let mut event_changed = false;
        groups.retain_mut(|group| {
            let Some(Json::Array(handlers)) = group.get_mut("hooks") else {
                return true;
            };
            let before = handlers.len();
            handlers.retain(|h| !is_picket_handler(h, agent));
            if handlers.len() == before {
                return true;
            }
            event_changed = true;
            !handlers.is_empty()
        });
        changed |= event_changed;
        !(event_changed && groups.is_empty())
    });

    if changed && events.is_empty() {
        root_entries.remove(hooks_idx);
    }
    Ok(changed)
}

/// Replaces Picket's entries for `agent` with fresh ones built from `specs`, appended after
/// any existing groups. Idempotent.
pub fn install(root: &mut Json, agent: &str, specs: &[HookSpec], bin: &str) -> Result<()> {
    remove(root, agent)?;
    let Json::Object(root_entries) = root else {
        bail!("settings root is not a JSON object");
    };
    if !root_entries.iter().any(|(k, _)| k == "hooks") {
        root_entries.push(("hooks".into(), Json::Object(Vec::new())));
    }
    let Some(Json::Object(events)) = root.get_mut("hooks") else {
        bail!("`hooks` is not a JSON object");
    };

    for s in specs {
        if !events.iter().any(|(k, _)| k == s.event) {
            events.push((s.event.into(), Json::Array(Vec::new())));
        }
        let groups = events
            .iter_mut()
            .find(|(k, _)| k == s.event)
            .map(|(_, v)| v)
            .expect("event key was just ensured");
        let Json::Array(groups) = groups else {
            bail!("`hooks.{}` is not a JSON array", s.event);
        };

        let handler = Json::Object(vec![
            ("type".into(), Json::String("command".into())),
            (
                "command".into(),
                Json::String(command_for(bin, agent, s.event)),
            ),
            ("timeout".into(), Json::Number(s.timeout.into())),
        ]);
        let mut group = Vec::new();
        if let Some(m) = s.matcher {
            group.push(("matcher".into(), Json::String(m.into())));
        }
        group.push(("hooks".into(), Json::Array(vec![handler])));
        groups.push(Json::Object(group));
    }
    Ok(())
}

/// Status of Picket's hooks in a config.
pub struct Status {
    pub missing: Vec<HookSpec>,
    /// Commands of installed Picket handlers that do not run `bin`.
    pub foreign_commands: Vec<String>,
}

/// Checks which of `specs` are installed for `agent`, and whether they run `bin`.
pub fn status(root: &Json, agent: &str, specs: &[HookSpec], bin: &str) -> Status {
    let hooks = root.get("hooks");
    let mut missing = Vec::new();
    let mut foreign_commands = Vec::new();
    for s in specs {
        let groups = hooks
            .and_then(|h| h.get(s.event))
            .and_then(Json::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let handlers: Vec<&str> = groups
            .iter()
            .filter(|g| g.get("matcher").and_then(Json::as_str) == s.matcher)
            .filter_map(|g| g.get("hooks").and_then(Json::as_array))
            .flatten()
            .filter_map(|h| h.get("command").and_then(Json::as_str))
            .filter(|c| is_picket_command(c, agent))
            .collect();
        if handlers.is_empty() {
            missing.push(*s);
        }
        let expected = command_for(bin, agent, s.event);
        for c in handlers {
            if c != expected && !foreign_commands.iter().any(|f| f == c) {
                foreign_commands.push(c.to_owned());
            }
        }
    }
    Status {
        missing,
        foreign_commands,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_path() {
        assert_eq!(
            command_for("/Applications/My Apps/picket", "claude", "Stop"),
            "\"/Applications/My Apps/picket\" hook claude Stop"
        );
        assert_eq!(
            command_for("/a\"b$/picket", "codex", "Stop"),
            "\"/a\\\"b\\$/picket\" hook codex Stop"
        );
    }

    #[test]
    fn identifies_picket_commands() {
        assert!(is_picket_command(
            "\"/usr/bin/picket\" hook claude Stop",
            "claude"
        ));
        assert!(is_picket_command(
            "/opt/Picket.app/bin/x hook claude Stop",
            "claude"
        ));
        assert!(!is_picket_command(
            "\"/usr/bin/picket\" hook codex Stop",
            "claude"
        ));
        assert!(!is_picket_command("echo hook claude Stop", "claude"));
        assert!(!is_picket_command("picket-lint --all", "claude"));
    }

    #[test]
    fn remove_leaves_mixed_user_group() {
        let mut v = Json::parse(
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"},{"type":"command","command":"picket hook claude Stop"}]}]}}"#,
        )
        .unwrap();
        assert!(remove(&mut v, "claude").unwrap());
        assert_eq!(
            v,
            Json::parse(
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"say done"}]}]}}"#
            )
            .unwrap()
        );
    }
}
