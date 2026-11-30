use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::report::Reporter;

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
        if !readme.contains(&rel) {
            reporter.error(
                "docs-references",
                Some(&readme_path),
                &format!("Missing reference to {rel}"),
            );
        }
    }
}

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
