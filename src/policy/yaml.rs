//! Checks YAML filenames for the required extension.

use std::ffi::OsStr;
use std::path::Path;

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

/// Renames discovered `.yaml` files without overwriting existing destinations.
pub fn sync_yaml_extensions<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a Path>,
) -> Result<Vec<String>, String> {
    let mut renames = Vec::new();
    for path in paths {
        if path.extension() != Some(OsStr::new("yaml")) {
            continue;
        }
        let metadata = std::fs::symlink_metadata(path)
            .map_err(|err| format!("cannot inspect '{}': {err}", path.display()))?;
        if !metadata.is_file() {
            return Err(format!(
                "refusing to rename non-regular file '{}'",
                path.display()
            ));
        }
        let dest = path.with_extension("yml");
        match std::fs::symlink_metadata(&dest) {
            Ok(_) => return Err(format!("refusing to overwrite '{}'", dest.display())),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(format!("cannot inspect '{}': {err}", dest.display())),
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
