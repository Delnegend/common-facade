//! Checks that the README references repository documentation.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::report::Reporter;

/// Reports Markdown files under `docs` that are not linked from the README.
pub fn check_docs_references(root: &Path, reporter: &mut Reporter) {
    let docs_dir = root.join("docs");
    if !docs_dir.is_dir() {
        return;
    }

    let mut md_files = Vec::new();
    if let Err(err) = collect_markdown(&docs_dir, &mut md_files) {
        reporter.error("docs-references", Some(&docs_dir), &err);
        return;
    }
    md_files.sort();
    if md_files.is_empty() {
        return;
    }

    let readme_path = root.join("README.md");
    let readme = match std::fs::read_to_string(&readme_path) {
        Ok(content) => content,
        Err(err) => {
            reporter.error(
                "docs-references",
                Some(&readme_path),
                &format!("cannot read README.md: {err}"),
            );
            return;
        }
    };

    for file in md_files {
        let rel = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        if !has_link_to(&readme, &rel) {
            reporter.error(
                "docs-references",
                Some(&readme_path),
                &format!("Missing reference to {rel}"),
            );
        }
    }
}

/// Determines whether the README contains a link to a documentation path.
fn has_link_to(readme: &str, path: &str) -> bool {
    readme.lines().any(|line| {
        line.match_indices("](").any(|(index, _)| {
            if !line.get(..index).is_some_and(|label| label.contains('[')) {
                return false;
            }
            let Some(destination) = line.get(index.saturating_add(2)..) else {
                return false;
            };
            let destination = destination.trim_start();
            let destination = destination.strip_prefix('<').map_or_else(
                || {
                    destination
                        .split_once(')')
                        .map(|(target, _)| target.split_whitespace().next().unwrap_or_default())
                },
                |angle| {
                    angle.split_once('>').and_then(|(target, rest)| {
                        (rest.trim_start().starts_with(')')
                            || (rest.starts_with(char::is_whitespace) && rest.contains(')')))
                        .then_some(target)
                    })
                },
            );
            destination.is_some_and(|target| {
                let target = target.strip_prefix("./").unwrap_or(target);
                let target = target.split(['#', '?']).next().unwrap_or_default();
                target == path
            })
        })
    })
}

/// Recursively collects Markdown files from a directory.
fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| format!("failed to read '{}': {err}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("failed to read entry: {err}"))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|err| format!("failed to inspect '{}': {err}", path.display()))?;
        if file_type.is_dir() {
            collect_markdown(&path, out)?;
        } else if file_type.is_file() && path.extension() == Some(OsStr::new("md")) {
            out.push(path);
        }
    }
    Ok(())
}
