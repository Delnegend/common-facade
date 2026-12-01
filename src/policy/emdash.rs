//! Rejects em dashes in tracked text files.

use crate::git::TrackedFiles;
use crate::report::Reporter;

/// Unicode em dash character prohibited by the policy.
const EM_DASH: char = '\u{2014}';

/// Reports em dashes in tracked UTF-8 text files.
pub fn check_emdash(tracked: &TrackedFiles, reporter: &mut Reporter) {
    for path in &tracked.files {
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(err) => {
                reporter.error("emdash", Some(path), &format!("cannot inspect file: {err}"));
                continue;
            }
        };
        if !metadata.is_file() {
            continue;
        }
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) => {
                reporter.error("emdash", Some(path), &format!("cannot read file: {err}"));
                continue;
            }
        };
        let prefix_len = bytes.len().min(8000);
        if bytes
            .get(..prefix_len)
            .is_some_and(|slice| slice.contains(&0))
        {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        for (idx, line) in text.lines().enumerate() {
            if line.contains(EM_DASH) {
                let line_num = idx.saturating_add(1);
                reporter.error(
                    "emdash",
                    Some(path),
                    &format!(
                        "line {line_num}: em dash found in tracked file; use hyphens, colons, or parentheses instead"
                    ),
                );
            }
        }
    }
}
