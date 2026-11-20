//! `picket install`, `picket uninstall` and the config part of `picket doctor`.
//!
//! Edits the agent's hooks config (Claude Code `settings.json`, Codex `hooks.json`) so the
//! agent runs `picket hook <agent> <Event>`. Only Picket's own entries are ever touched;
//! everything else, including key order, is preserved.

mod diff;
mod doctor;
mod hooks;
mod json;

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};

use self::hooks::HookSpec;
use self::json::Json;

pub use self::doctor::doctor_report;

/// What `run` does to the agent's config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
}

/// Agents the installer supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Agent {
    Claude,
    Codex,
}

const SUPPORTED: &str = "claude, codex";

impl Agent {
    fn parse(name: &str) -> Result<Agent> {
        match name {
            "claude" => Ok(Agent::Claude),
            "codex" => Ok(Agent::Codex),
            other => bail!("unknown agent `{other}`; supported agents: {SUPPORTED}"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
        }
    }

    fn specs(self) -> &'static [HookSpec] {
        match self {
            Agent::Claude => hooks::CLAUDE,
            Agent::Codex => hooks::CODEX,
        }
    }

    /// Default config path: `~/.claude/settings.json`, or `$CODEX_HOME/hooks.json`
    /// (default `~/.codex/hooks.json`).
    fn default_path(self) -> Result<PathBuf> {
        match self {
            Agent::Claude => Ok(home_dir()?.join(".claude").join("settings.json")),
            Agent::Codex => match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
                Some(dir) => Ok(PathBuf::from(dir).join("hooks.json")),
                None => Ok(home_dir()?.join(".codex").join("hooks.json")),
            },
        }
    }
}

fn home_dir() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("cannot find the home directory (HOME is not set)"))
}

/// The picket binary that hooks should run: `PICKET_BIN`, else the current executable.
fn picket_bin() -> Result<String> {
    if let Some(bin) = std::env::var_os("PICKET_BIN").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(bin).to_string_lossy().into_owned());
    }
    let exe = std::env::current_exe().context("cannot resolve the picket executable path")?;
    // Keep symlinks such as a Homebrew `bin/picket` so hooks survive upgrades; only make
    // a relative path absolute.
    let exe = if exe.is_absolute() {
        exe
    } else {
        fs::canonicalize(&exe).unwrap_or(exe)
    };
    Ok(exe.to_string_lossy().into_owned())
}

/// Installs or uninstalls Picket's hooks for `agent`.
///
/// `settings` overrides the config path. Prints a diff and asks for confirmation on stdin
/// unless `yes`; `dry_run` prints the diff and writes nothing.
pub fn run(
    action: Action,
    agent: &str,
    settings: Option<PathBuf>,
    dry_run: bool,
    yes: bool,
) -> Result<()> {
    let agent = Agent::parse(agent)?;
    let path = match settings {
        Some(p) => p,
        None => agent.default_path()?,
    };
    let bin = picket_bin()?;
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut confirm = || -> Result<bool> {
        let mut out = io::stdout().lock();
        write!(out, "Apply? [y/N] ")?;
        out.flush()?;
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line)?;
        Ok(matches!(
            line.trim().to_ascii_lowercase().as_str(),
            "y" | "yes"
        ))
    };
    apply(
        action,
        agent,
        &path,
        &bin,
        Options { dry_run, yes },
        &mut out,
        &mut confirm,
    )
}

#[derive(Debug, Clone, Copy)]
struct Options {
    dry_run: bool,
    yes: bool,
}

/// Reads a config file. Returns `(raw text, parsed)`; a missing file is `None`.
fn read_config(path: &Path) -> Result<Option<(String, Json)>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    let json = Json::parse(&text)
        .with_context(|| format!("{} is not valid JSON; fix it and retry", path.display()))?;
    if !matches!(json, Json::Object(_)) {
        bail!("{} does not contain a JSON object", path.display());
    }
    Ok(Some((text, json)))
}

/// The testable core of [`run`]: all paths and I/O are explicit.
fn apply(
    action: Action,
    agent: Agent,
    path: &Path,
    bin: &str,
    opts: Options,
    out: &mut dyn Write,
    confirm: &mut dyn FnMut() -> Result<bool>,
) -> Result<()> {
    let existing = read_config(path)?;
    let (old_text, original) = match &existing {
        Some((text, json)) => (text.clone(), json.clone()),
        None => (String::new(), Json::Object(Vec::new())),
    };

    let mut updated = original.clone();
    match action {
        Action::Install => {
            hooks::install(&mut updated, agent.name(), agent.specs(), bin)?;
            if existing.is_some() && updated == original {
                writeln!(
                    out,
                    "Picket hooks are already installed in {}.",
                    path.display()
                )?;
                return Ok(());
            }
        }
        Action::Uninstall => {
            if existing.is_none() || !hooks::remove(&mut updated, agent.name())? {
                writeln!(out, "No Picket hooks found in {}.", path.display())?;
                return Ok(());
            }
        }
    }

    let new_text = updated.to_pretty();
    let shown = path.display().to_string();
    let old_label = if existing.is_some() {
        shown.clone()
    } else {
        "/dev/null".to_owned()
    };
    out.write_all(diff::unified(&old_text, &new_text, &old_label, &shown).as_bytes())?;

    if opts.dry_run {
        writeln!(out, "Dry run: nothing written.")?;
        return Ok(());
    }
    if !opts.yes && !confirm()? {
        writeln!(out, "Aborted: nothing written.")?;
        return Ok(());
    }

    // Write through a symlinked settings file (e.g. managed dotfiles) instead of replacing it.
    let target = if existing.is_some() {
        fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
    } else {
        path.to_path_buf()
    };
    if existing.is_some() {
        let backup = backup(&target)?;
        writeln!(out, "Backup: {}", backup.display())?;
    } else if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    write_atomic(&target, &new_text)?;
    writeln!(out, "Wrote {}.", path.display())?;

    match (action, agent) {
        (Action::Install, Agent::Codex) => writeln!(
            out,
            "Codex runs new or changed hooks only after you trust them: run /hooks in Codex and \
             review the Picket hooks. Reinstalling with a different picket path needs re-trusting."
        )?,
        (Action::Install, Agent::Claude) => writeln!(
            out,
            "New Claude Code sessions will use the Picket hooks. Run `picket doctor` to check."
        )?,
        (Action::Uninstall, _) => {}
    }
    Ok(())
}

/// Copies `path` to `<name>.picket-backup-<UTC timestamp>` next to it.
fn backup(path: &Path) -> Result<PathBuf> {
    let stamp = time::OffsetDateTime::now_utc()
        .format(time::macros::format_description!(
            "[year][month][day]T[hour][minute][second]Z"
        ))
        .context("cannot format timestamp")?;
    let name = path
        .file_name()
        .ok_or_else(|| anyhow!("{} has no file name", path.display()))?
        .to_string_lossy()
        .into_owned();
    let base = format!("{name}.picket-backup-{stamp}");
    let mut candidate = path.with_file_name(&base);
    let mut n = 1;
    while candidate.exists() {
        candidate = path.with_file_name(format!("{base}-{n}"));
        n += 1;
    }
    fs::copy(path, &candidate)
        .with_context(|| format!("cannot write backup {}", candidate.display()))?;
    Ok(candidate)
}

/// Writes via a temp file in the same directory and a rename, keeping the original's
/// permissions.
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| anyhow!("{} has no file name", path.display()))?
        .to_string_lossy()
        .into_owned();
    let tmp = path.with_file_name(format!(".{name}.picket-tmp-{}", std::process::id()));
    let result = (|| -> Result<()> {
        // Create the temp file with the original's mode (0600 for a new file), so the
        // settings are never readable by others, even briefly.
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let mode = fs::metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o777);
            options.mode(mode);
        }
        let _ = fs::remove_file(&tmp);
        {
            use std::io::Write;
            let mut f = options
                .open(&tmp)
                .with_context(|| format!("cannot create {}", tmp.display()))?;
            f.write_all(text.as_bytes())
                .with_context(|| format!("cannot write {}", tmp.display()))?;
        }
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests;
