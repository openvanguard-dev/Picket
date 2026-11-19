//! Writes the JSON Schemas for the Picket wire types to `spec/schemas/`.
//!
//! Run after any change to `picket-protocol` types:
//! `cargo run -p picket-protocol --bin gen-schemas`.
//! Pass `--check` to fail (exit 1) instead of writing when a file is stale.
//! `tests/schemas.rs` includes this file to compare against the committed copies.

use std::path::PathBuf;

use picket_protocol::{Decision, Event, Message, Request, Session};
use schemars::{JsonSchema, generate::SchemaSettings};

/// Directory holding the committed schemas.
pub fn schema_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/schemas")
}

fn render<T: JsonSchema>() -> String {
    let schema = SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<T>();
    let mut out = serde_json::to_string_pretty(&schema).expect("schemas always serialize");
    out.push('\n');
    out
}

/// Every schema file as `(file name, contents)`.
pub fn all_schemas() -> Vec<(&'static str, String)> {
    vec![
        ("message.schema.json", render::<Message>()),
        ("decision.schema.json", render::<Decision>()),
        ("request.schema.json", render::<Request>()),
        ("event.schema.json", render::<Event>()),
        ("session.schema.json", render::<Session>()),
    ]
}

fn main() {
    let check = std::env::args().any(|a| a == "--check");
    let dir = schema_dir();
    let mut stale = Vec::new();
    if !check {
        std::fs::create_dir_all(&dir).expect("create spec/schemas");
    }
    for (name, contents) in all_schemas() {
        let path = dir.join(name);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(contents.as_str()) {
                stale.push(name);
            }
        } else {
            std::fs::write(&path, contents)
                .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            println!("wrote {}", path.display());
        }
    }
    if !stale.is_empty() {
        eprintln!(
            "stale schemas: {}; run `cargo run -p picket-protocol --bin gen-schemas`",
            stale.join(", ")
        );
        std::process::exit(1);
    }
}
