use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
fn bytes_to_path(root: &Path, bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    root.join(OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn bytes_to_path(root: &Path, bytes: &[u8]) -> PathBuf {
    root.join(String::from_utf8_lossy(bytes).as_ref())
}

#[derive(Debug, Default)]
pub struct TrackedFiles {
    pub files: BTreeSet<PathBuf>,
    pub manifests: BTreeSet<PathBuf>,
    pub symlink_manifests: BTreeSet<PathBuf>,
    pub has_rust_sources: bool,
    pub is_git_repo: bool,
}

pub fn discover_tracked(root: &Path) -> Result<TrackedFiles, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--stage", "-z"])
        .env("LC_ALL", "C")
        .output()
        .map_err(|err| format!("failed to run git ls-files: {err}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return discover_filesystem(root);
        }
        return Err(format!("git ls-files failed: {}", stderr.trim()));
    }

    let mut tracked = TrackedFiles {
        is_git_repo: true,
        ..TrackedFiles::default()
    };

    for entry in output.stdout.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let Some(tab_pos) = entry.iter().position(|&b| b == b'\t') else {
            continue;
        };
        let Some(info) = entry.get(..tab_pos) else {
            continue;
        };
        let Some(rest_start) = tab_pos.checked_add(1) else {
            continue;
        };
        let Some(filename_bytes) = entry.get(rest_start..) else {
            continue;
        };
        let mode = info.split(|&b| b == b' ').next().unwrap_or_default();
        if mode == b"160000" {
            continue;
        }

        let path = bytes_to_path(root, filename_bytes);
        let is_symlink = mode == b"120000"
            || path
                .symlink_metadata()
                .is_ok_and(|meta| meta.file_type().is_symlink());

        tracked.files.insert(path.clone());
        if path.file_name() == Some(OsStr::new("Cargo.toml")) {
            tracked.manifests.insert(path.clone());
            if is_symlink {
                tracked.symlink_manifests.insert(path);
            }
        } else if path.extension() == Some(OsStr::new("rs")) {
            tracked.has_rust_sources = true;
        }
    }

    Ok(tracked)
}

fn discover_filesystem(root: &Path) -> Result<TrackedFiles, String> {
    let mut tracked = TrackedFiles::default();
    walk_dir(root, &mut tracked)?;
    Ok(tracked)
}

fn walk_dir(dir: &Path, tracked: &mut TrackedFiles) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| format!("failed to read directory '{}': {err}", dir.display()))?;

    for entry in entries {
        let entry = entry.map_err(|err| format!("failed to read directory entry: {err}"))?;
        let path = entry.path();
        let file_name = entry.file_name();
        if file_name == ".git" || file_name == "target" || file_name == "node_modules" {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|err| format!("failed to read file type for '{}': {err}", path.display()))?;
        if file_type.is_dir() {
            walk_dir(&path, tracked)?;
        } else {
            tracked.files.insert(path.clone());
            if path.file_name() == Some(OsStr::new("Cargo.toml")) {
                tracked.manifests.insert(path.clone());
                if file_type.is_symlink() {
                    tracked.symlink_manifests.insert(path);
                }
            } else if path.extension() == Some(OsStr::new("rs")) {
                tracked.has_rust_sources = true;
            }
        }
    }
    Ok(())
}
