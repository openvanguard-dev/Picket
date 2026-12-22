//! Acceptance test F10 and installer behaviour. Every test uses a temp dir, an explicit
//! settings path and an explicit binary path; nothing touches real config or env vars.

use super::*;
use serde_json::{Value, json};

const BIN: &str = "/opt/picket test/bin/picket";

/// A settings file with unrelated hooks and keys, deliberately not in sorted key order.
const ORIGINAL: &str = r#"{
  "zeta": true,
  "model": "opus",
  "permissions": {
    "defaultMode": "default",
    "allow": [
      "Bash(npm run test:*)"
    ]
  },
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "~/bin/check-bash.sh",
            "timeout": 5
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "say done"
          }
        ]
      }
    ]
  },
  "alpha": {
    "y": 1,
    "b": 2
  }
}
"#;

fn run_at(action: Action, agent: Agent, path: &Path, dry_run: bool) -> String {
    let mut out = Vec::new();
    let mut confirm = || -> Result<bool> { panic!("must not prompt with --yes or --dry-run") };
    apply(
        action,
        agent,
        path,
        BIN,
        Options { dry_run, yes: true },
        &mut out,
        &mut confirm,
    )
    .unwrap();
    String::from_utf8(out).unwrap()
}

fn read_value(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains(".picket-backup-"))
        .collect();
    v.sort();
    v
}

/// The Picket groups under `event`, as (matcher, command, timeout).
fn picket_groups(v: &Value, agent: &str, event: &str) -> Vec<(Option<String>, String, u64)> {
    v["hooks"][event]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| {
            let matcher = g.get("matcher").and_then(Value::as_str).map(str::to_owned);
            g["hooks"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| hooks::is_picket_command(h["command"].as_str().unwrap_or(""), agent))
                .map(move |h| {
                    (
                        matcher.clone(),
                        h["command"].as_str().unwrap().to_owned(),
                        h["timeout"].as_u64().unwrap(),
                    )
                })
        })
        .collect()
}

#[test]
fn f10_claude_install_uninstall_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, ORIGINAL).unwrap();
    let original: Value = serde_json::from_str(ORIGINAL).unwrap();

    // Install: backup made, entries present with the right matchers and timeouts.
    let out = run_at(Action::Install, Agent::Claude, &path, false);
    assert!(out.contains("+++ "), "diff printed: {out}");
    let b = backups(dir.path());
    assert_eq!(b.len(), 1);
    assert_eq!(fs::read_to_string(&b[0]).unwrap(), ORIGINAL);

    let v = read_value(&path);
    let cmd = |e: &str| format!("\"{BIN}\" hook claude {e}");
    for e in [
        "SessionStart",
        "SessionEnd",
        "UserPromptSubmit",
        "Stop",
        "SubagentStart",
        "SubagentStop",
    ] {
        assert_eq!(
            picket_groups(&v, "claude", e),
            vec![(None, cmd(e), 10)],
            "{e}"
        );
    }
    assert_eq!(
        picket_groups(&v, "claude", "Notification"),
        vec![(Some(String::new()), cmd("Notification"), 10)]
    );
    assert_eq!(
        picket_groups(&v, "claude", "PostToolUse"),
        vec![(Some("*".into()), cmd("PostToolUse"), 10)]
    );
    assert_eq!(
        picket_groups(&v, "claude", "PreToolUse"),
        vec![(Some("*".into()), cmd("PreToolUse"), 130)],
        "one PreToolUse entry so AskUserQuestion fires the hook once"
    );
    assert_eq!(
        picket_groups(&v, "claude", "PermissionRequest"),
        vec![(Some("*".into()), cmd("PermissionRequest"), 610)]
    );

    // Unrelated content unchanged and still first, in original order.
    for key in ["zeta", "model", "permissions", "alpha"] {
        assert_eq!(v[key], original[key], "{key}");
    }
    assert_eq!(
        v["hooks"]["PreToolUse"][0],
        original["hooks"]["PreToolUse"][0]
    );
    assert_eq!(v["hooks"]["Stop"][0], original["hooks"]["Stop"][0]);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\n  \"zeta\": true,\n  \"model\": \"opus\",\n"));
    assert!(text.find("\"alpha\"").unwrap() > text.find("\"hooks\"").unwrap());
    assert!(text.contains("\"y\": 1,\n    \"b\": 2"));
    assert!(text.ends_with("}\n"));

    // Install again: no duplicates, no rewrite.
    let after_first = text.clone();
    let out = run_at(Action::Install, Agent::Claude, &path, false);
    assert!(out.contains("already installed"), "{out}");
    assert_eq!(fs::read_to_string(&path).unwrap(), after_first);
    assert_eq!(backups(dir.path()).len(), 1);
    assert_eq!(
        picket_groups(&read_value(&path), "claude", "PreToolUse").len(),
        1
    );

    // Uninstall: semantically and byte-for-byte equal to the original.
    run_at(Action::Uninstall, Agent::Claude, &path, false);
    assert_eq!(read_value(&path), original);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert_eq!(backups(dir.path()).len(), 2, "uninstall backs up too");

    // Uninstall again: nothing to do.
    let out = run_at(Action::Uninstall, Agent::Claude, &path, false);
    assert!(out.contains("No Picket hooks"), "{out}");
}

#[test]
fn reinstall_with_new_binary_replaces_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, ORIGINAL).unwrap();
    run_at(Action::Install, Agent::Claude, &path, false);

    let mut out = Vec::new();
    apply(
        Action::Install,
        Agent::Claude,
        &path,
        "/usr/local/bin/picket",
        Options {
            dry_run: false,
            yes: true,
        },
        &mut out,
        &mut || Ok(true),
    )
    .unwrap();
    let v = read_value(&path);
    let pre = picket_groups(&v, "claude", "PreToolUse");
    assert_eq!(pre.len(), 1);
    assert!(
        pre.iter()
            .all(|(_, c, _)| c.starts_with("\"/usr/local/bin/picket\""))
    );
    run_at(Action::Uninstall, Agent::Claude, &path, false);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
}

#[test]
fn no_hooks_key_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let original = "{\n  \"model\": \"opus\"\n}\n";
    fs::write(&path, original).unwrap();
    run_at(Action::Install, Agent::Claude, &path, false);
    assert!(read_value(&path)["hooks"]["PermissionRequest"].is_array());
    run_at(Action::Uninstall, Agent::Claude, &path, false);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, ORIGINAL).unwrap();
    let out = run_at(Action::Install, Agent::Claude, &path, true);
    assert!(out.contains("+    \"PermissionRequest\": ["), "{out}");
    assert!(out.contains("Dry run"));
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert!(backups(dir.path()).is_empty());

    // Missing file and missing parent dir: still nothing created.
    let missing = dir.path().join("nested").join("settings.json");
    run_at(Action::Install, Agent::Claude, &missing, true);
    assert!(!missing.exists());
    assert!(!dir.path().join("nested").exists());
}

#[test]
fn declined_confirmation_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, ORIGINAL).unwrap();
    let mut out = Vec::new();
    let mut asked = false;
    apply(
        Action::Install,
        Agent::Claude,
        &path,
        BIN,
        Options {
            dry_run: false,
            yes: false,
        },
        &mut out,
        &mut || {
            asked = true;
            Ok(false)
        },
    )
    .unwrap();
    assert!(asked);
    assert_eq!(fs::read_to_string(&path).unwrap(), ORIGINAL);
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn missing_file_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".claude").join("settings.json");
    run_at(Action::Install, Agent::Claude, &path, false);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\n  \"hooks\": {\n"));
    assert!(text.ends_with("}\n"));
    assert!(backups(path.parent().unwrap()).is_empty());
    run_at(Action::Uninstall, Agent::Claude, &path, false);
    assert_eq!(read_value(&path), json!({}));
}

#[test]
fn invalid_json_is_rejected_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, "{ not json").unwrap();
    let mut out = Vec::new();
    let err = apply(
        Action::Install,
        Agent::Claude,
        &path,
        BIN,
        Options {
            dry_run: false,
            yes: true,
        },
        &mut out,
        &mut || Ok(true),
    )
    .unwrap_err();
    assert!(format!("{err:#}").contains("not valid JSON"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
}

#[test]
fn unknown_agent_lists_supported() {
    let err = run(Action::Install, "cursor", None, true, true).unwrap_err();
    assert_eq!(
        err.to_string(),
        "unknown agent `cursor`; supported agents: claude, codex"
    );
}

#[test]
fn codex_install_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hooks.json");
    let original = r#"{
  "description": "mine",
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash",
        "hooks": [
          {
            "type": "command",
            "command": "python3 policy.py",
            "timeout": 30
          }
        ]
      }
    ]
  }
}
"#;
    fs::write(&path, original).unwrap();
    let out = run_at(Action::Install, Agent::Codex, &path, false);
    assert!(out.contains("/hooks"), "trust reminder: {out}");
    let v = read_value(&path);
    let cmd = |e: &str| format!("\"{BIN}\" hook codex {e}");
    assert_eq!(
        picket_groups(&v, "codex", "SessionEnd"),
        vec![(None, cmd("SessionEnd"), 3)]
    );
    assert_eq!(
        picket_groups(&v, "codex", "PermissionRequest"),
        vec![(Some("*".into()), cmd("PermissionRequest"), 610)]
    );
    assert_eq!(
        picket_groups(&v, "codex", "PreToolUse"),
        vec![(Some("*".into()), cmd("PreToolUse"), 10)]
    );
    assert!(v["hooks"].get("Notification").is_none());
    // Claude entries are separate from Codex entries.
    assert!(
        !hooks::remove(
            &mut Json::parse(&fs::read_to_string(&path).unwrap()).unwrap(),
            "claude"
        )
        .unwrap()
    );

    run_at(Action::Uninstall, Agent::Codex, &path, false);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn doctor_reports_status_and_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let claude = dir.path().join("settings.json");
    let codex = dir.path().join("hooks.json");
    fs::write(
        &claude,
        r#"{"env":{"API_TOKEN":"sekrit"},"permissions":{"defaultMode":"auto","allow":["Bash(*)","Read","Bash(git status)"]}}"#,
    )
    .unwrap();

    let r = doctor::report(Ok(BIN.into()), Ok(&claude), Ok(&codex));
    assert!(r.contains(&format!("picket binary: {BIN}")), "{r}");
    assert!(r.contains(&format!("claude settings: {}", claude.display())));
    assert!(r.contains("claude hooks: not installed"));
    assert!(r.contains("claude permissions.defaultMode: auto"));
    assert!(r.contains("warning: Permission prompts rarely appear in auto mode, so Picket will mostly show questions and task updates"));
    assert!(r.contains("Bash(*)"));
    assert!(!r.contains("Bash(git status)"));
    assert!(r.contains("(missing)"), "codex file missing: {r}");
    assert!(!r.contains("sekrit"));

    run_at(Action::Install, Agent::Claude, &claude, false);
    let r = doctor::report(Ok(BIN.into()), Ok(&claude), Ok(&codex));
    assert!(r.contains("claude hooks: installed (10 entries)"), "{r}");
    assert!(!r.contains("does not run this picket binary"));

    // Remove the PreToolUse group by hand: reported as missing.
    let mut v = read_value(&claude);
    v["hooks"]["PreToolUse"].as_array_mut().unwrap().remove(0);
    fs::write(&claude, serde_json::to_string(&v).unwrap()).unwrap();
    let r = doctor::report(Ok("/elsewhere/picket".into()), Ok(&claude), Ok(&codex));
    assert!(r.contains("missing: PreToolUse[*]"), "{r}");
    assert!(r.contains("does not run this picket binary"), "{r}");

    run_at(Action::Install, Agent::Codex, &codex, false);
    let r = doctor::report(Ok(BIN.into()), Ok(&claude), Ok(&codex));
    assert!(r.contains("(present)"));
    assert!(r.contains("codex hooks: installed (7 entries)"), "{r}");
}

#[test]
fn reinstall_drops_legacy_ask_user_question_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let legacy = format!(
        r#"{{"hooks":{{"PreToolUse":[{{"matcher":"AskUserQuestion","hooks":[{{"type":"command","command":"\"{BIN}\" hook claude PreToolUse","timeout":130}}]}}]}}}}"#
    );
    fs::write(&path, legacy).unwrap();
    run_at(Action::Install, Agent::Claude, &path, false);
    assert_eq!(
        picket_groups(&read_value(&path), "claude", "PreToolUse"),
        vec![(
            Some("*".into()),
            format!("\"{BIN}\" hook claude PreToolUse"),
            130
        )]
    );
}

#[cfg(unix)]
#[test]
fn symlinked_settings_stay_symlinked() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("dotfiles-settings.json");
    let link = dir.path().join("settings.json");
    fs::write(&real, ORIGINAL).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();

    run_at(Action::Install, Agent::Claude, &link, false);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(read_value(&real)["hooks"]["PermissionRequest"].is_array());
    assert_eq!(backups(dir.path()).len(), 1);

    run_at(Action::Uninstall, Agent::Claude, &link, false);
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), ORIGINAL);
}

#[cfg(unix)]
#[test]
fn rewrites_keep_private_settings_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, "{}\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    super::write_atomic(&path, "{\"a\":1}\n").unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":1}\n");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(leftovers.len(), 1);
}
