pub mod config;
pub mod template;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::facade::config::Config;
use crate::report::Reporter;

#[must_use]
pub fn find_facade_file(dir: &Path) -> Option<PathBuf> {
    let short_path = dir.join("README.yml");
    if short_path.is_file() {
        return Some(short_path);
    }
    let long_path = dir.join("README.yaml");
    if long_path.is_file() {
        return Some(long_path);
    }
    None
}

#[must_use]
pub fn files_to_generate(cfg: &Config, year: i32) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert("README.md".to_string(), template::build_readme(cfg));

    if !cfg.license.unlicensed {
        let has_mit = cfg.license.types.iter().any(|t| t == "MIT");
        let has_apache = cfg.license.types.iter().any(|t| t == "APACHE-2.0");
        if has_mit && has_apache {
            files.insert(
                "LICENSE-MIT".to_string(),
                template::build_license_mit(cfg, year),
            );
            files.insert(
                "LICENSE-APACHE".to_string(),
                template::build_license_apache(cfg, year),
            );
        } else if has_apache {
            let fname = if cfg.license.filename.is_empty() {
                "LICENSE-APACHE".to_string()
            } else {
                cfg.license.filename.clone()
            };
            files.insert(fname, template::build_license_apache(cfg, year));
        } else if has_mit {
            let fname = if cfg.license.filename.is_empty() {
                "LICENSE-MIT".to_string()
            } else {
                cfg.license.filename.clone()
            };
            files.insert(fname, template::build_license_mit(cfg, year));
        }
    }

    files
}

pub fn sync_facade_file(facade_file: &Path) -> Result<Vec<String>, String> {
    let data = std::fs::read_to_string(facade_file)
        .map_err(|err| format!("cannot read '{}': {err}", facade_file.display()))?;
    let cfg = Config::parse(&data)
        .map_err(|err| format!("configuration error in '{}': {err}", facade_file.display()))?;
    let out_dir = facade_file
        .parent()
        .ok_or_else(|| format!("'{}' has no parent directory", facade_file.display()))?;
    let year = template::current_utc_year();
    let expected = files_to_generate(&cfg, year);

    let mut written = Vec::new();
    for (name, content) in expected {
        let dest = out_dir.join(&name);
        let unchanged = std::fs::read_to_string(&dest).is_ok_and(|existing| existing == content);
        if !unchanged {
            std::fs::write(&dest, content)
                .map_err(|err| format!("failed to write '{}': {err}", dest.display()))?;
            written.push(name);
        }
    }
    Ok(written)
}

pub fn check_facade_dir(root: &Path, reporter: &mut Reporter) {
    let Some(facade_file) = find_facade_file(root) else {
        reporter.error(
            "facade",
            Some(&root.join("README.yml")),
            "missing README.yml",
        );
        return;
    };
    check_facade_file(&facade_file, reporter);
}

pub fn check_facade_file(facade_file: &Path, reporter: &mut Reporter) {
    let data = match std::fs::read_to_string(facade_file) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "facade",
                Some(facade_file),
                &format!("cannot read configuration: {err}"),
            );
            return;
        }
    };
    let cfg = match Config::parse(&data) {
        Ok(c) => c,
        Err(err) => {
            reporter.error("facade", Some(facade_file), &err);
            return;
        }
    };
    let Some(out_dir) = facade_file.parent() else {
        reporter.error("facade", Some(facade_file), "path has no parent directory");
        return;
    };
    let year = template::current_utc_year();
    let expected = files_to_generate(&cfg, year);

    for (name, content) in expected {
        let dest = out_dir.join(&name);
        match std::fs::read_to_string(&dest) {
            Ok(actual) if actual == content => {}
            Ok(_) => reporter.error(
                "facade",
                Some(&dest),
                &format!(
                    "content differs from {} (run `stencil sync`)",
                    facade_file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
            ),
            Err(_) => reporter.error(
                "facade",
                Some(&dest),
                &format!(
                    "missing generated file for {} (run `stencil sync`)",
                    facade_file
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                ),
            ),
        }
    }
}
