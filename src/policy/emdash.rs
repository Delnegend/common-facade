use crate::git::TrackedFiles;
use crate::report::Reporter;

const EM_DASH: char = '\u{2014}';

pub fn check_emdash(tracked: &TrackedFiles, reporter: &mut Reporter) {
    for path in &tracked.files {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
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
