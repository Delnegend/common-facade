use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use toml_edit::{DocumentMut, InlineTable, Item, Table, Value};

use crate::git::TrackedFiles;
use crate::report::Reporter;

pub const CLIPPY_DENIED_GROUPS: [&str; 2] = ["pedantic", "nursery"];

pub const CLIPPY_DENIED_LINTS: [&str; 13] = [
    "unwrap_used",
    "expect_used",
    "indexing_slicing",
    "arithmetic_side_effects",
    "unreachable",
    "unimplemented",
    "unchecked_time_subtraction",
    "todo",
    "string_slice",
    "panic_in_result_fn",
    "panic",
    "exit",
    "as_conversions",
];

pub const DEFAULT_CLIPPY_TOML: &str = "\
allow-unwrap-in-tests = true
allow-expect-in-tests = true
allow-panic-in-tests = true
allow-indexing-slicing-in-tests = true
";

pub const DEFAULT_CARGO_CONFIG_TOML: &str = "\
[registry]
# Enforced by Cargo 1.100 and later; the update workflow checks support first.
global-min-publish-age = \"14 days\"

[resolver]
incompatible-publish-age = \"deny\"
";

const CLIPPY_TEST_FLAGS: [&str; 4] = [
    "allow-unwrap-in-tests",
    "allow-expect-in-tests",
    "allow-panic-in-tests",
    "allow-indexing-slicing-in-tests",
];

#[derive(Debug, Deserialize)]
struct CargoMetadata {
    workspace_root: String,
    workspace_members: Vec<String>,
    packages: Vec<CargoPackage>,
}

#[derive(Debug, Deserialize)]
struct CargoPackage {
    id: String,
    manifest_path: String,
}

struct WorkspaceGroup {
    root_manifest: PathBuf,
    members: Vec<PathBuf>,
}

pub fn check_rust(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    for sym in &tracked.symlink_manifests {
        reporter.error(
            "config-policy",
            Some(sym),
            "Cargo.toml: symlink manifests are not allowed",
        );
    }

    if tracked.manifests.is_empty() {
        if tracked.has_rust_sources {
            reporter.error(
                "config-policy",
                Some(root),
                "Cargo.toml: Rust source is tracked but no manifest is tracked",
            );
        }
        return;
    }

    check_clippy_toml(root, tracked, reporter);
    check_cargo_config_toml(root, tracked, reporter);

    let mut parsed_manifests: BTreeMap<PathBuf, DocumentMut> = BTreeMap::new();
    for manifest_path in &tracked.manifests {
        if tracked.symlink_manifests.contains(manifest_path) {
            continue;
        }
        match read_toml_doc(manifest_path) {
            Ok(doc) => {
                parsed_manifests.insert(manifest_path.clone(), doc);
            }
            Err(err) => {
                reporter.error(
                    "config-policy",
                    Some(manifest_path),
                    &format!("Cargo.toml: cannot read or parse manifest: {err}"),
                );
            }
        }
    }

    let workspaces = resolve_workspaces(root, tracked, &parsed_manifests, reporter);
    for ws in workspaces {
        check_workspace(&ws, &parsed_manifests, reporter);
    }
}

pub fn sync_rust(root: &Path, tracked: &TrackedFiles) -> Result<Vec<String>, String> {
    if tracked.manifests.is_empty() {
        return Ok(Vec::new());
    }

    let mut written = Vec::new();

    if sync_clippy_toml(root)? {
        written.push("clippy.toml".to_string());
    }
    if sync_cargo_config_toml(root)? {
        written.push(".cargo/config.toml".to_string());
    }

    let mut parsed_manifests: BTreeMap<PathBuf, DocumentMut> = BTreeMap::new();
    for manifest_path in &tracked.manifests {
        if tracked.symlink_manifests.contains(manifest_path) {
            continue;
        }
        let doc = read_toml_doc(manifest_path)
            .map_err(|err| format!("cannot read or parse '{}': {err}", manifest_path.display()))?;
        parsed_manifests.insert(manifest_path.clone(), doc);
    }

    let mut dummy_reporter = Reporter::new(root, crate::report::ResolvedFormat::Human);
    let workspaces = resolve_workspaces(root, tracked, &parsed_manifests, &mut dummy_reporter);
    if dummy_reporter.error_count() > 0 {
        return Err("failed to resolve Cargo workspaces during sync".to_string());
    }

    for ws in workspaces {
        let changed_paths = sync_workspace(&ws, &mut parsed_manifests)?;
        for path in changed_paths {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            written.push(rel);
        }
    }

    Ok(written)
}

fn check_clippy_toml(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    let path = root.join("clippy.toml");
    if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
        reporter.error(
            "config-policy",
            Some(&path),
            "clippy.toml: expected a tracked file",
        );
        return;
    }
    let doc = match read_toml_doc(&path) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(&path),
                &format!("clippy.toml: cannot read or parse configuration: {err}"),
            );
            return;
        }
    };
    for key in CLIPPY_TEST_FLAGS {
        match doc.get(key).and_then(Item::as_bool) {
            Some(true) => {}
            Some(false) => reporter.error(
                "config-policy",
                Some(&path),
                &format!("{key}: actual false; expected true"),
            ),
            None => {
                let actual = doc.get(key).map_or_else(
                    || "<missing>".to_string(),
                    |v| v.to_string().trim().to_string(),
                );
                reporter.error(
                    "config-policy",
                    Some(&path),
                    &format!("{key}: actual {actual}; expected true"),
                );
            }
        }
    }
}

fn cargo_age_is_valid(value: &str) -> bool {
    let mut parts = value.split_whitespace();
    let (Some(amount), Some(unit), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    if amount.is_empty() || !amount.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let seconds = match unit {
        "second" | "seconds" => 1u64,
        "minute" | "minutes" => 60,
        "hour" | "hours" => 3_600,
        "day" | "days" => 86_400,
        "week" | "weeks" => 604_800,
        "month" | "months" => 2_592_000,
        _ => return false,
    };
    let amount = amount.bytes().fold(0u64, |n, byte| {
        n.saturating_mul(10)
            .saturating_add(u64::from(byte.saturating_sub(b'0')))
    });
    amount.saturating_mul(seconds) >= 604_800
}

fn check_cargo_config_toml(root: &Path, tracked: &TrackedFiles, reporter: &mut Reporter) {
    let path = root.join(".cargo/config.toml");
    if (tracked.is_git_repo && !tracked.files.contains(&path)) || !path.is_file() {
        reporter.error(
            "config-policy",
            Some(&path),
            ".cargo/config.toml: expected a tracked file",
        );
        return;
    }
    let doc = match read_toml_doc(&path) {
        Ok(d) => d,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(&path),
                &format!(".cargo/config.toml: cannot read or parse configuration: {err}"),
            );
            return;
        }
    };

    let age = doc
        .get("registry")
        .and_then(|t| t.get("global-min-publish-age"));
    if !age.and_then(Item::as_str).is_some_and(cargo_age_is_valid) {
        let actual = age.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(&path),
            &format!(
                "registry.global-min-publish-age: actual {actual}; expected duration >= \"7 days\""
            ),
        );
    }
    check_nested_str(
        &doc,
        &path,
        "resolver",
        "incompatible-publish-age",
        "deny",
        reporter,
    );
}

fn check_nested_str(
    doc: &DocumentMut,
    path: &Path,
    section: &str,
    key: &str,
    expected: &str,
    reporter: &mut Reporter,
) {
    let item = doc.get(section).and_then(|s| s.get(key));
    match item.and_then(Item::as_str) {
        Some(actual) if actual == expected => {}
        _ => {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(path),
                &format!("{section}.{key}: actual {actual}; expected '{expected}'"),
            );
        }
    }
}

fn sync_clippy_toml(root: &Path) -> Result<bool, String> {
    let path = root.join("clippy.toml");
    if !path.is_file() {
        std::fs::write(&path, DEFAULT_CLIPPY_TOML)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }

    let original = std::fs::read_to_string(&path)
        .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
    let mut doc: DocumentMut = original
        .parse()
        .map_err(|err| format!("failed to parse '{}': {err}", path.display()))?;
    let mut changed = false;
    for key in CLIPPY_TEST_FLAGS {
        if doc.get(key).and_then(Item::as_bool) != Some(true) {
            doc.insert(key, toml_edit::value(true));
            changed = true;
        }
    }
    if changed {
        let updated = doc.to_string();
        if updated != original {
            std::fs::write(&path, updated)
                .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
            return Ok(true);
        }
    }
    Ok(false)
}

fn sync_cargo_config_toml(root: &Path) -> Result<bool, String> {
    let path = root.join(".cargo/config.toml");
    if !path.is_file() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
        }
        std::fs::write(&path, DEFAULT_CARGO_CONFIG_TOML)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }

    let original = std::fs::read_to_string(&path)
        .map_err(|err| format!("failed to read '{}': {err}", path.display()))?;
    let mut doc: DocumentMut = original
        .parse()
        .map_err(|err| format!("failed to parse '{}': {err}", path.display()))?;
    if !doc
        .get("registry")
        .and_then(|t| t.get("global-min-publish-age"))
        .and_then(Item::as_str)
        .is_some_and(cargo_age_is_valid)
        && let Some(reg) = ensure_table(doc.as_table_mut(), "registry")
    {
        reg.insert("global-min-publish-age", toml_edit::value("14 days"));
    }

    if doc
        .get("resolver")
        .and_then(|t| t.get("incompatible-publish-age"))
        .and_then(Item::as_str)
        != Some("deny")
        && let Some(res) = ensure_table(doc.as_table_mut(), "resolver")
    {
        res.insert("incompatible-publish-age", toml_edit::value("deny"));
    }

    let updated = doc.to_string();
    if updated != original {
        std::fs::write(&path, updated)
            .map_err(|err| format!("failed to write '{}': {err}", path.display()))?;
        return Ok(true);
    }
    Ok(false)
}

fn load_cargo_metadata(
    manifest_path: &Path,
    temp_home: Option<&Path>,
    reporter: &mut Reporter,
) -> Option<CargoMetadata> {
    let mut cmd = Command::new("cargo");
    cmd.args([
        "metadata",
        "--offline",
        "--no-deps",
        "--format-version",
        "1",
        "--manifest-path",
    ])
    .arg(manifest_path)
    .env("CARGO_NET_OFFLINE", "true");
    if let Some(home) = temp_home {
        cmd.env("CARGO_HOME", home);
    }

    let output = match cmd.output() {
        Ok(out) => out,
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                &format!("cargo metadata failed to execute: {err}"),
            );
            return None;
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        reporter.error(
            "config-policy",
            Some(manifest_path),
            &format!("cargo metadata failed: {}", stderr.trim()),
        );
        return None;
    }

    match serde_json::from_slice::<CargoMetadata>(&output.stdout) {
        Ok(m) => Some(m),
        Err(err) => {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                &format!("cargo metadata returned invalid JSON: {err}"),
            );
            None
        }
    }
}

fn resolve_workspaces(
    root: &Path,
    tracked: &TrackedFiles,
    parsed: &BTreeMap<PathBuf, DocumentMut>,
    reporter: &mut Reporter,
) -> Vec<WorkspaceGroup> {
    let mut covered = BTreeSet::new();
    let mut groups = Vec::new();
    let temp_home = create_temp_cargo_home();

    for manifest_path in parsed.keys() {
        if covered.contains(manifest_path) {
            continue;
        }
        let Some(metadata) = load_cargo_metadata(
            manifest_path,
            temp_home.as_ref().ok().map(PathBuf::as_path),
            reporter,
        ) else {
            continue;
        };

        let ws_root_dir = PathBuf::from(&metadata.workspace_root);
        let ws_root_manifest = ws_root_dir
            .canonicalize()
            .unwrap_or(ws_root_dir)
            .join("Cargo.toml");

        let member_ids: BTreeSet<&str> = metadata
            .workspace_members
            .iter()
            .map(String::as_str)
            .collect();

        let members: Vec<PathBuf> = metadata
            .packages
            .iter()
            .filter(|pkg| member_ids.contains(pkg.id.as_str()))
            .map(|pkg| {
                let p = PathBuf::from(&pkg.manifest_path);
                p.canonicalize().unwrap_or(p)
            })
            .collect();

        if members.len() != member_ids.len() {
            reporter.error(
                "config-policy",
                Some(manifest_path),
                "cargo metadata omitted workspace member packages",
            );
            continue;
        }

        let mut valid = true;
        let mut all_paths = Vec::with_capacity(members.len().saturating_add(1));
        all_paths.push(ws_root_manifest.clone());
        all_paths.extend(members.iter().cloned());

        for member_path in &all_paths {
            if !member_path.starts_with(root) {
                reporter.error(
                    "config-policy",
                    Some(manifest_path),
                    &format!(
                        "workspace manifest outside checkout: {}",
                        member_path.display()
                    ),
                );
                valid = false;
            } else if tracked.is_git_repo && !tracked.manifests.contains(member_path) {
                reporter.error(
                    "config-policy",
                    Some(member_path),
                    "Cargo.toml: workspace root or member is not tracked",
                );
                valid = false;
            } else if !parsed.contains_key(member_path) {
                valid = false;
            }
        }

        for p in all_paths {
            covered.insert(p);
        }

        if valid {
            groups.push(WorkspaceGroup {
                root_manifest: ws_root_manifest,
                members,
            });
        }
    }

    if let Ok(home) = temp_home {
        let _ = std::fs::remove_dir_all(home);
    }

    groups
}

fn create_temp_cargo_home() -> Result<PathBuf, std::io::Error> {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("stencil-cargo-{pid}-{nanos}"));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn check_workspace(
    ws: &WorkspaceGroup,
    parsed: &BTreeMap<PathBuf, DocumentMut>,
    reporter: &mut Reporter,
) {
    let Some(root_doc) = parsed.get(&ws.root_manifest) else {
        return;
    };

    check_release_profile(&ws.root_manifest, root_doc, reporter);

    for member in &ws.members {
        let Some(member_doc) = parsed.get(member) else {
            continue;
        };
        let lints_item = member_doc.get("lints");
        let inherits_workspace = lints_item
            .and_then(|l| l.get("workspace"))
            .and_then(Item::as_bool)
            == Some(true);

        let (lint_path, prefix, clippy_item) = if inherits_workspace {
            if let Some(tbl) = lints_item.and_then(Item::as_table_like)
                && tbl.len() != 1
            {
                reporter.error(
                    "config-policy",
                    Some(member),
                    "lints.workspace: inherited lints conflict with local lint entries",
                );
            }
            let ws_clippy = root_doc
                .get("workspace")
                .and_then(|w| w.get("lints"))
                .and_then(|l| l.get("clippy"));
            (&ws.root_manifest, "workspace.lints.clippy", ws_clippy)
        } else {
            let local_clippy = lints_item.and_then(|l| l.get("clippy"));
            (member, "lints.clippy", local_clippy)
        };

        check_clippy_lints(lint_path, prefix, clippy_item, reporter);
    }
}

fn check_release_profile(root_manifest: &Path, doc: &DocumentMut, reporter: &mut Reporter) {
    let release = doc.get("profile").and_then(|p| p.get("release"));

    if let Some(opt) = release.and_then(|r| r.get("opt-level"))
        && opt.as_integer() != Some(3)
    {
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!(
                "profile.release.opt-level: actual {}; expected 3 (or omitted)",
                opt.to_string().trim()
            ),
        );
    }

    let lto = release.and_then(|r| r.get("lto"));
    if lto.and_then(Item::as_str) != Some("thin") {
        let actual = lto.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.lto: actual {actual}; expected \"thin\""),
        );
    }

    let cgu = release.and_then(|r| r.get("codegen-units"));
    if cgu.and_then(Item::as_integer) != Some(1) {
        let actual = cgu.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.codegen-units: actual {actual}; expected 1"),
        );
    }

    let strip = release.and_then(|r| r.get("strip"));
    let strip_ok = strip.and_then(Item::as_bool) == Some(true)
        || strip.and_then(Item::as_str) == Some("symbols");
    if !strip_ok {
        let actual = strip.map_or_else(
            || "<missing>".to_string(),
            |v| v.to_string().trim().to_string(),
        );
        reporter.error(
            "config-policy",
            Some(root_manifest),
            &format!("profile.release.strip: actual {actual}; expected true or \"symbols\""),
        );
    }
}

fn parse_lint_spec(item: &Item) -> Option<(&str, i64)> {
    if let Some(level) = item.as_str() {
        return Some((level, 0));
    }
    let tbl = item.as_table_like()?;
    let mut level: Option<&str> = None;
    let mut priority: i64 = 0;
    for (k, v) in tbl.iter() {
        match k {
            "level" => level = v.as_str(),
            "priority" => priority = v.as_integer()?,
            _ => return None,
        }
    }
    Some((level?, priority))
}

fn check_clippy_lints(
    lint_path: &Path,
    prefix: &str,
    clippy_item: Option<&Item>,
    reporter: &mut Reporter,
) {
    let clippy_tbl = clippy_item.and_then(Item::as_table_like);
    let mut priorities: BTreeMap<&str, i64> = BTreeMap::new();

    for key in CLIPPY_DENIED_GROUPS {
        let item = clippy_tbl.and_then(|t| t.get(key));
        let valid = item
            .and_then(parse_lint_spec)
            .filter(|&(lvl, prio)| lvl == "deny" && prio <= -1);
        if let Some((_, prio)) = valid {
            priorities.insert(key, prio);
        } else {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(lint_path),
                &format!(
                    "{prefix}.{key}: actual {actual}; expected deny with integer priority <= -1"
                ),
            );
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        let item = clippy_tbl.and_then(|t| t.get(key));
        let valid = item
            .and_then(parse_lint_spec)
            .filter(|&(lvl, _)| lvl == "deny" || lvl == "forbid");
        if let Some((_, prio)) = valid {
            priorities.insert(key, prio);
        } else {
            let actual = item.map_or_else(
                || "<missing>".to_string(),
                |v| v.to_string().trim().to_string(),
            );
            reporter.error(
                "config-policy",
                Some(lint_path),
                &format!(
                    "{prefix}.{key}: actual {actual}; expected deny or forbid with integer priority higher than both groups"
                ),
            );
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        if let Some(&lint_prio) = priorities.get(key) {
            let lower_than_group = CLIPPY_DENIED_GROUPS.iter().any(|group| {
                priorities
                    .get(group)
                    .is_some_and(|&group_prio| lint_prio <= group_prio)
            });
            if lower_than_group {
                reporter.error(
                    "config-policy",
                    Some(lint_path),
                    &format!(
                        "{prefix}.{key}.priority: actual {lint_prio}; expected higher than both group priorities"
                    ),
                );
            }
        }
    }
}

fn sync_workspace(
    ws: &WorkspaceGroup,
    parsed: &mut BTreeMap<PathBuf, DocumentMut>,
) -> Result<Vec<PathBuf>, String> {
    let mut changed_files = Vec::new();
    let is_multi_member_workspace = parsed
        .get(&ws.root_manifest)
        .is_some_and(|doc| doc.get("workspace").is_some());

    if let Some(root_doc) = parsed.get_mut(&ws.root_manifest) {
        let before = root_doc.to_string();
        patch_release_profile(root_doc);
        if is_multi_member_workspace
            && let Some(ws_tbl) = ensure_table(root_doc.as_table_mut(), "workspace")
            && let Some(lints_tbl) = ensure_implicit_table(ws_tbl, "lints")
            && let Some(clippy_tbl) = ensure_table(lints_tbl, "clippy")
        {
            patch_clippy_lints(clippy_tbl);
        }
        let after = root_doc.to_string();
        if after != before {
            std::fs::write(&ws.root_manifest, &after).map_err(|err| {
                format!("failed to write '{}': {err}", ws.root_manifest.display())
            })?;
            changed_files.push(ws.root_manifest.clone());
        }
    }

    for member in &ws.members {
        let Some(member_doc) = parsed.get_mut(member) else {
            continue;
        };
        let before = member_doc.to_string();
        if is_multi_member_workspace {
            let has_local_clippy = member_doc
                .get("lints")
                .and_then(|l| l.get("clippy"))
                .is_some();
            if has_local_clippy {
                if let Some(lints_tbl) = ensure_implicit_table(member_doc.as_table_mut(), "lints")
                    && let Some(clippy_tbl) = ensure_table(lints_tbl, "clippy")
                {
                    patch_clippy_lints(clippy_tbl);
                }
            } else if let Some(lints_tbl) = ensure_table(member_doc.as_table_mut(), "lints")
                && lints_tbl.get("workspace").and_then(Item::as_bool) != Some(true)
            {
                lints_tbl.clear();
                lints_tbl.insert("workspace", toml_edit::value(true));
            }
        } else if let Some(lints_tbl) = ensure_implicit_table(member_doc.as_table_mut(), "lints")
            && let Some(clippy_tbl) = ensure_table(lints_tbl, "clippy")
        {
            patch_clippy_lints(clippy_tbl);
        }

        let after = member_doc.to_string();
        if after != before {
            std::fs::write(member, &after)
                .map_err(|err| format!("failed to write '{}': {err}", member.display()))?;
            if !changed_files.contains(member) {
                changed_files.push(member.clone());
            }
        }
    }

    Ok(changed_files)
}

fn patch_release_profile(doc: &mut DocumentMut) {
    let Some(profile_tbl) = ensure_implicit_table(doc.as_table_mut(), "profile") else {
        return;
    };
    let Some(release_tbl) = ensure_table(profile_tbl, "release") else {
        return;
    };

    if let Some(opt) = release_tbl.get("opt-level")
        && opt.as_integer() != Some(3)
    {
        release_tbl.insert("opt-level", toml_edit::value(3));
    }
    if release_tbl.get("lto").and_then(Item::as_str) != Some("thin") {
        release_tbl.insert("lto", toml_edit::value("thin"));
    }
    if release_tbl.get("codegen-units").and_then(Item::as_integer) != Some(1) {
        release_tbl.insert("codegen-units", toml_edit::value(1));
    }
    let strip_ok = release_tbl.get("strip").and_then(Item::as_bool) == Some(true)
        || release_tbl.get("strip").and_then(Item::as_str) == Some("symbols");
    if !strip_ok {
        release_tbl.insert("strip", toml_edit::value(true));
    }
}

fn patch_clippy_lints(clippy_tbl: &mut Table) {
    let mut max_group_prio: i64 = -1;
    for key in CLIPPY_DENIED_GROUPS {
        let valid = clippy_tbl
            .get(key)
            .and_then(parse_lint_spec)
            .filter(|&(lvl, prio)| lvl == "deny" && prio <= -1);
        if let Some((_, prio)) = valid {
            if prio > max_group_prio {
                max_group_prio = prio;
            }
        } else {
            let mut inline = InlineTable::new();
            inline.insert("level", Value::from("deny"));
            inline.insert("priority", Value::from(-1));
            clippy_tbl.insert(key, Item::Value(Value::InlineTable(inline)));
        }
    }

    for key in CLIPPY_DENIED_LINTS {
        let valid = clippy_tbl
            .get(key)
            .and_then(parse_lint_spec)
            .is_some_and(|(lvl, prio)| (lvl == "deny" || lvl == "forbid") && prio > max_group_prio);
        if !valid {
            clippy_tbl.insert(key, toml_edit::value("deny"));
        }
    }
}

fn ensure_table<'a>(parent: &'a mut Table, key: &str) -> Option<&'a mut Table> {
    if !parent.get(key).is_some_and(Item::is_table) {
        parent.insert(key, Item::Table(Table::new()));
    }
    parent.get_mut(key).and_then(Item::as_table_mut)
}

fn ensure_implicit_table<'a>(parent: &'a mut Table, key: &str) -> Option<&'a mut Table> {
    if !parent.get(key).is_some_and(Item::is_table) {
        let mut tbl = Table::new();
        tbl.set_implicit(true);
        parent.insert(key, Item::Table(tbl));
    }
    parent.get_mut(key).and_then(Item::as_table_mut)
}

fn read_toml_doc(path: &Path) -> Result<DocumentMut, String> {
    let content = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
    content
        .parse::<DocumentMut>()
        .map_err(|err| err.to_string())
}
