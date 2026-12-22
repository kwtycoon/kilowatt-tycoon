//! Version numbers written in the integrator docs must match the code.
//!
//! A doc states a version with one of the fixed phrases below followed by
//! the number, for example "Company interface 12" or "network checkpoint 9".
//! Optional `format`, `version` or `revision` and Markdown emphasis may sit
//! between the phrase and the number. Every such statement is checked.

use std::path::{Path, PathBuf};

use kwt_company::{Company, player::PlayerSessions, server::Network};
use kwt_engine::headless::StationCheckpoint;

const PHRASES: [(&str, u32); 5] = [
    ("company interface", Company::INTERFACE_VERSION),
    ("company checkpoint", Company::CHECKPOINT_VERSION),
    (
        "player sessions checkpoint",
        PlayerSessions::CHECKPOINT_VERSION,
    ),
    ("network checkpoint", Network::CHECKPOINT_VERSION),
    ("station checkpoint", StationCheckpoint::VERSION),
];

/// Dated evidence logs quote the versions of past builds.
const HISTORY: [&str; 1] = ["V2_RELEASE_PLAN.md"];

fn docs() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("spec"))
        .expect("spec directory")
        .map(|entry| entry.expect("spec entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .filter(|path| !HISTORY.iter().any(|name| path.ends_with(name)))
        .collect();
    files.push(root.join("tools/network/README.md"));
    files.push(root.join("tools/network/integration.md"));
    files.sort();
    files
}

/// The number written after `phrase` at byte `at`, if there is one.
fn number_after(text: &str, at: usize) -> Option<u32> {
    let mut rest = text[at..].trim_start_matches([' ', '*']);
    for word in ["format", "version", "revision"] {
        if let Some(after) = rest.strip_prefix(word) {
            rest = after.trim_start_matches([' ', '*']);
        }
    }
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

#[test]
fn documented_versions_match_the_code() {
    let mut found = [0usize; PHRASES.len()];
    let mut wrong = Vec::new();
    for path in docs() {
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
            .to_lowercase()
            .replace('\n', " ");
        for (index, (phrase, expected)) in PHRASES.iter().enumerate() {
            for (start, _) in text.match_indices(phrase) {
                let Some(written) = number_after(&text, start + phrase.len()) else {
                    continue;
                };
                found[index] += 1;
                if written != *expected {
                    let name = path.file_name().unwrap().to_string_lossy();
                    wrong.push(format!(
                        "{name}: \"{phrase} {written}\", code has {expected}"
                    ));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "docs disagree with the code:\n{}",
        wrong.join("\n")
    );
    for ((phrase, _), count) in PHRASES.iter().zip(found) {
        assert!(count > 0, "no doc states \"{phrase} <number>\"");
    }
}
