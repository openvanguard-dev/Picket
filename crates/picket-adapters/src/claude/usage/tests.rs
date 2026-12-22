use std::io::Write;
use std::path::{Path, PathBuf};

use super::*;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/fixtures/claude/2.1.353/transcript/SESSION.jsonl"
);

/// Totals of the recorded 2.1.353 session, computed independently while recording.
const MAIN: TokenUsage = TokenUsage {
    input: 4,
    output: 381,
    cache_read: 60736,
    cache_write: 37896,
    thinking: 222,
};
const SUBAGENT: TokenUsage = TokenUsage {
    input: 4,
    output: 196,
    cache_read: 36001,
    cache_write: 43381,
    thinking: 67,
};

fn sum(a: TokenUsage, b: TokenUsage) -> TokenUsage {
    let mut t = a;
    t.add(&b);
    t
}

/// A temp directory that is removed on drop.
struct Dir(PathBuf);
impl Dir {
    fn new() -> Dir {
        let d = std::env::temp_dir().join(format!("picket-usage-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn append(path: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

fn assistant(id: &str, input: u64, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","message":{{"id":"{id}","role":"assistant","usage":{{"input_tokens":{input},"output_tokens":{output},"cache_read_input_tokens":10,"cache_creation_input_tokens":5,"output_tokens_details":{{"thinking_tokens":1}}}}}}}}"#
    ) + "\n"
}

#[test]
fn recorded_session_with_subagent() {
    let mut t = UsageTally::new(FIXTURE);
    assert_eq!(t.total(), None);
    assert!(t.refresh().unwrap());
    assert_eq!(t.total(), Some(sum(MAIN, SUBAGENT)));
    // Nothing new: no change.
    assert!(!t.refresh().unwrap());
}

#[test]
fn split_lines_count_once() {
    let d = Dir::new();
    let main = d.0.join("S.jsonl");
    // One response written as two lines (thinking + tool_use) with the same id.
    append(&main, &assistant("m1", 2, 100));
    append(&main, &assistant("m1", 2, 100));
    append(
        &main,
        r#"{"type":"user","message":{"role":"user","content":"usage"}}"#,
    );
    append(&main, "\n");
    let mut t = UsageTally::new(&main);
    t.refresh().unwrap();
    let total = t.total().unwrap();
    assert_eq!((total.input, total.output, total.thinking), (2, 100, 1));
    // A later line for the same id replaces its usage rather than adding.
    append(&main, &assistant("m1", 2, 140));
    assert!(t.refresh().unwrap());
    assert_eq!(t.total().unwrap().output, 140);
}

#[test]
fn partial_last_line_waits() {
    let d = Dir::new();
    let main = d.0.join("S.jsonl");
    let line = assistant("m1", 1, 7);
    let (head, tail) = line.split_at(40);
    append(&main, head);
    let mut t = UsageTally::new(&main);
    assert!(!t.refresh().unwrap());
    assert_eq!(t.total(), None);
    append(&main, tail);
    assert!(t.refresh().unwrap());
    assert_eq!(t.total().unwrap().output, 7);
}

#[test]
fn new_subagent_files_and_malformed_lines() {
    let d = Dir::new();
    let main = d.0.join("S.jsonl");
    append(&main, "not json \"usage\" \"assistant\"\n");
    append(&main, &assistant("m1", 1, 10));
    let mut t = UsageTally::new(&main);
    t.refresh().unwrap();
    assert_eq!(t.total().unwrap().output, 10);

    let sub = d.0.join("S").join("subagents");
    std::fs::create_dir_all(&sub).unwrap();
    append(&sub.join("agent-a1.jsonl"), &assistant("m2", 1, 20));
    append(&sub.join("agent-a1.meta.json"), &assistant("m9", 1, 999));
    assert!(t.refresh().unwrap());
    assert_eq!(t.total().unwrap().output, 30);

    // A transcript reported elsewhere (SubagentStop's agent_transcript_path).
    let other = d.0.join("elsewhere.jsonl");
    append(&other, &assistant("m3", 1, 5));
    t.track(&other);
    t.refresh().unwrap();
    assert_eq!(t.total().unwrap().output, 35);
}

#[test]
fn every_iteration_counts_including_advisor_calls() {
    let d = Dir::new();
    let main = d.0.join("S.jsonl");
    // Shape recorded from Claude Code 2.1.353 with an advisor call: the top level
    // covers only the two `message` iterations.
    append(
        &main,
        &(r#"{"type":"assistant","message":{"id":"m1","usage":{"input_tokens":4,"output_tokens":321,"cache_read_input_tokens":472957,"cache_creation_input_tokens":2346,"output_tokens_details":{"thinking_tokens":40},"iterations":[{"type":"message","input_tokens":2,"output_tokens":26,"cache_read_input_tokens":236089,"cache_creation_input_tokens":779},{"type":"advisor_message","model":"claude-opus-5-5","input_tokens":207549,"output_tokens":5295,"cache_read_input_tokens":0,"cache_creation_input_tokens":0},{"type":"message","input_tokens":2,"output_tokens":295,"cache_read_input_tokens":236868,"cache_creation_input_tokens":1567}]}}}"#.to_owned() + "\n"),
    );
    let mut t = UsageTally::new(&main);
    t.refresh().unwrap();
    assert_eq!(
        t.total().unwrap(),
        TokenUsage {
            input: 207_553,
            output: 5_616,
            cache_read: 472_957,
            cache_write: 2_346,
            thinking: 40,
        }
    );
}

#[test]
fn missing_transcript_is_not_an_error() {
    let mut t = UsageTally::new("/nonexistent/picket/S.jsonl");
    assert!(!t.refresh().unwrap());
    assert_eq!(t.total(), None);
}
