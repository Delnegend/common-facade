//! Checks and synchronizes YAML and Compose filenames.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::report::Reporter;

/// Reports a YAML file whose name ends in `.yaml` instead of `.yml`.
pub fn check_yaml_extension(path: &Path, reporter: &mut Reporter) {
    if path.extension() == Some(OsStr::new("yaml")) {
        reporter.error(
            "yaml-extension",
            Some(path),
            "use the .yml extension instead of .yaml",
        );
    }
}

/// Reports legacy Compose filenames that should use `compose.yml`.
pub fn check_compose_filename(path: &Path, reporter: &mut Reporter) {
    if matches!(
        path.file_name().and_then(OsStr::to_str),
        Some("docker-compose.yml" | "docker-compose.yaml")
    ) {
        reporter.error(
            "compose-filename",
            Some(path),
            "use compose.yml instead of docker-compose.yml or docker-compose.yaml",
        );
    }
}

/// Returns the canonical filename for a managed YAML or Compose file.
pub fn canonical_path(path: &Path) -> Option<PathBuf> {
    match path.file_name().and_then(OsStr::to_str) {
        Some("docker-compose.yml" | "docker-compose.yaml") => {
            Some(path.with_file_name("compose.yml"))
        }
        _ if path.extension() == Some(OsStr::new("yaml")) => Some(path.with_extension("yml")),
        _ => None,
    }
}

/// Renames discovered YAML and Compose files without overwriting destinations.
pub fn sync_yaml_extensions<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<Vec<String>, String> {
    let mut renames = Vec::new();
    for path in paths {
        let Some(dest) = canonical_path(path) else {
            continue;
        };
        let metadata = std::fs::symlink_metadata(path)
            .map_err(|err| format!("cannot inspect '{}': {err}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!(
                "refusing to rename non-regular file '{}'",
                path.display()
            ));
        }
        match std::fs::symlink_metadata(&dest) {
            Ok(_) => return Err(format!("refusing to overwrite '{}'", dest.display())),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("cannot inspect '{}': {err}", dest.display())),
        }
        if renames.iter().any(|(_, existing)| existing == &dest) {
            return Err(format!(
                "multiple files would be renamed to '{}'",
                dest.display()
            ));
        }
        renames.push((path.to_path_buf(), dest));
    }

    let mut actions = Vec::new();
    for (source, dest) in renames {
        // Creating a hard link fails if the destination exists, unlike `rename` on Unix.
        std::fs::hard_link(&source, &dest).map_err(|err| {
            format!(
                "cannot rename '{}' to '{}': {err}",
                source.display(),
                dest.display()
            )
        })?;
        if let Err(err) = std::fs::remove_file(&source) {
            return Err(format!(
                "created '{}' but could not remove '{}': {err}",
                dest.display(),
                source.display()
            ));
        }
        let from = source.strip_prefix(root).unwrap_or(&source).display();
        let to = dest.strip_prefix(root).unwrap_or(&dest).display();
        actions.push(format!("{from} -> {to}"));
    }
    Ok(actions)
}
