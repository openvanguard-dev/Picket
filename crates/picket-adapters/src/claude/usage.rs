//! Token usage from Claude Code transcripts (verified on 2.1.353).
//!
//! Each assistant line of a transcript carries `message.usage`. One model response
//! is written as several lines (one per content block) that share `message.id` and
//! repeat the same usage, so lines are tallied per `message.id`: a repeated id
//! replaces its earlier usage instead of adding to it. Subagents write their own
//! transcripts next to the session's, in `<session>/subagents/agent-<id>.jsonl`.
//!
//! When a response includes server-side sub-calls (for example an advisor model),
//! `usage.iterations` lists each one, and the top-level numbers cover only the
//! agent's own iterations (`type: "message"`). The tally sums every iteration so that
//! all tokens spent for the session are counted; it falls back to the top-level
//! numbers when `iterations` is absent. Iterations carry no thinking breakdown, so
//! `thinking` comes from the top level.
//!
//! The tally reads files incrementally (byte offset per file, complete lines only),
//! so it is cheap to call again after every hook event.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use picket_protocol::TokenUsage;
use serde::Deserialize;

/// Running token totals for one session: its transcript plus its subagents'.
#[derive(Debug, Default)]
pub struct UsageTally {
    main: PathBuf,
    /// Byte offset read so far, per transcript file.
    offsets: HashMap<PathBuf, u64>,
    by_message: HashMap<String, TokenUsage>,
    total: TokenUsage,
}

impl UsageTally {
    /// A tally for the session transcript at `main`.
    pub fn new(main: impl Into<PathBuf>) -> Self {
        Self {
            main: main.into(),
            ..Self::default()
        }
    }

    /// The session transcript this tally reads.
    pub fn main(&self) -> &Path {
        &self.main
    }

    /// Adds a transcript to read, such as a subagent's from `SubagentStop`.
    pub fn track(&mut self, path: impl Into<PathBuf>) {
        self.offsets.entry(path.into()).or_insert(0);
    }

    /// Totals so far, or `None` before any model response was seen.
    pub fn total(&self) -> Option<TokenUsage> {
        (!self.by_message.is_empty()).then_some(self.total)
    }

    /// Reads what was appended since the last call to the session transcript and
    /// every subagent transcript. Returns true when the totals changed. Files that
    /// do not exist (yet) are skipped.
    pub fn refresh(&mut self) -> std::io::Result<bool> {
        let before = self.total;
        let mut files = vec![self.main.clone()];
        files.extend(subagent_transcripts(&self.main));
        files.extend(self.offsets.keys().cloned());
        files.sort();
        files.dedup();
        for f in files {
            match self.read_new(&f) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(self.total != before)
    }

    fn read_new(&mut self, path: &Path) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let offset = self.offsets.entry(path.to_path_buf()).or_insert(0);
        if len < *offset {
            // Rewritten: read it again. Tallying by message id makes this safe.
            *offset = 0;
        }
        if len == *offset {
            return Ok(());
        }
        file.seek(SeekFrom::Start(*offset))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut line = Vec::new();
        let mut updates = Vec::new();
        loop {
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            // Stop at the end, or at a last line that is still being written.
            if n == 0 || line.last() != Some(&b'\n') {
                break;
            }
            *offset += n as u64;
            if let Some(u) = parse_line(&line) {
                updates.push(u);
            }
        }
        for (id, usage) in updates {
            if let Some(old) = self.by_message.insert(id, usage) {
                self.total.sub(&old);
            }
            self.total.add(&usage);
        }
        Ok(())
    }
}

/// `<transcript without .jsonl>/subagents/agent-*.jsonl`, sorted.
pub fn subagent_transcripts(main: &Path) -> Vec<PathBuf> {
    let dir = main.with_extension("").join("subagents");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "jsonl")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("agent-"))
        })
        .collect();
    out.sort();
    out
}

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "requestId")]
    request_id: Option<String>,
    message: Option<Msg>,
}

#[derive(Deserialize)]
struct Msg {
    id: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    output_tokens_details: Option<OutputDetails>,
    #[serde(default)]
    iterations: Vec<Iteration>,
}

/// One model call inside a response (`usage.iterations[]`).
#[derive(Deserialize)]
struct Iteration {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

#[derive(Deserialize)]
struct OutputDetails {
    #[serde(default)]
    thinking_tokens: u64,
}

/// `(message id, usage)` for an assistant line with usage; `None` for anything else.
fn parse_line(line: &[u8]) -> Option<(String, TokenUsage)> {
    // Cheap pre-filter: most lines (tool results, user turns) have no usage.
    if !contains(line, b"\"usage\"") || !contains(line, b"\"assistant\"") {
        return None;
    }
    let entry: Line = serde_json::from_slice(line).ok()?;
    if entry.kind.as_deref() != Some("assistant") {
        return None;
    }
    let msg = entry.message?;
    let u = msg.usage?;
    let id = msg.id.or(entry.request_id)?;
    let thinking = u.output_tokens_details.map_or(0, |d| d.thinking_tokens);
    let usage = if u.iterations.is_empty() {
        TokenUsage {
            input: u.input_tokens,
            output: u.output_tokens,
            cache_read: u.cache_read_input_tokens,
            cache_write: u.cache_creation_input_tokens,
            thinking,
        }
    } else {
        u.iterations.iter().fold(
            TokenUsage {
                thinking,
                ..TokenUsage::default()
            },
            |mut t, i| {
                t.input += i.input_tokens;
                t.output += i.output_tokens;
                t.cache_read += i.cache_read_input_tokens;
                t.cache_write += i.cache_creation_input_tokens;
                t
            },
        )
    };
    Some((id, usage))
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests;
