pub mod templates;

use std::path::Path;

use crate::cli::InitRustArgs;
use crate::facade;

pub fn init_rust(args: &InitRustArgs) -> Result<bool, String> {
    std::fs::create_dir_all(&args.dir)
        .map_err(|err| format!("failed to create '{}': {err}", args.dir.display()))?;
    let root = args
        .dir
        .canonicalize()
        .map_err(|err| format!("failed to resolve '{}': {err}", args.dir.display()))?;

    let name = resolve_name(args.name.as_deref(), &root)?;
    let repo = resolve_repo(args.repo.as_deref(), &name);
    let files = build_rust_files(&name, &repo, args.workspace);

    if !args.force {
        check_no_conflicts(&root, &files)?;
    }

    for (rel, content) in &files {
        write_relative(&root, rel, content)?;
        println!("Created {rel}");
    }

    let facade_written = facade::sync_facade_file(&root.join("README.yml"))?;
    for rel in facade_written {
        println!("Generated {rel}");
    }

    Ok(true)
}

fn resolve_name(explicit: Option<&str>, root: &Path) -> Result<String, String> {
    if let Some(name) = explicit
        && !name.trim().is_empty()
    {
        return Ok(name.trim().to_string());
    }
    root.file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| "cannot infer project name from directory; pass --name".to_string())
}

fn resolve_repo(explicit: Option<&str>, name: &str) -> String {
    if let Some(repo) = explicit
        && !repo.trim().is_empty()
    {
        return repo.trim().to_string();
    }
    format!("Delnegend/{name}")
}

fn build_rust_files(name: &str, repo: &str, workspace: bool) -> Vec<(String, String)> {
    let mut files = Vec::new();
    if workspace {
        files.push((
            "Cargo.toml".to_string(),
            templates::workspace_root_cargo_toml(name, repo),
        ));
        files.push((
            format!("crates/{name}/Cargo.toml"),
            templates::workspace_member_cargo_toml(name),
        ));
        files.push((
            format!("crates/{name}/src/main.rs"),
            templates::MAIN_RS.to_string(),
        ));
    } else {
        files.push((
            "Cargo.toml".to_string(),
            templates::crate_cargo_toml(name, repo),
        ));
        files.push(("src/main.rs".to_string(), templates::MAIN_RS.to_string()));
    }

    files.extend([
        (
            "clippy.toml".to_string(),
            templates::clippy_toml().to_string(),
        ),
        (
            ".cargo/config.toml".to_string(),
            templates::cargo_config_toml().to_string(),
        ),
        (".gitignore".to_string(), templates::GITIGNORE.to_string()),
        (".justfile".to_string(), templates::justfile(workspace)),
        (
            ".github/workflows/ci.yml".to_string(),
            templates::WORKFLOW_CI.to_string(),
        ),
        (
            ".github/workflows/deps.yml".to_string(),
            templates::WORKFLOW_DEPS.to_string(),
        ),
        (
            ".github/workflows/auto-merge.yml".to_string(),
            templates::WORKFLOW_AUTO_MERGE.to_string(),
        ),
        (
            ".github/workflows/release.yml".to_string(),
            templates::workflow_release(name),
        ),
        ("README.yml".to_string(), templates::readme_yml(name, repo)),
        (
            "docs/architecture.md".to_string(),
            templates::docs_architecture(name, workspace),
        ),
        (
            "docs/development.md".to_string(),
            templates::docs_development(name),
        ),
        (
            "docs/deployment.md".to_string(),
            templates::docs_deployment(name, repo),
        ),
    ]);
    files
}

fn check_no_conflicts(root: &Path, files: &[(String, String)]) -> Result<(), String> {
    let existing: Vec<&str> = files
        .iter()
        .filter_map(|(rel, _)| root.join(rel).exists().then_some(rel.as_str()))
        .collect();
    if existing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "refusing to overwrite existing files (pass --force to overwrite): {}",
        existing.join(", ")
    ))
}

fn write_relative(root: &Path, rel: &str, content: &str) -> Result<(), String> {
    let dest = root.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create '{}': {err}", parent.display()))?;
    }
    std::fs::write(&dest, content)
        .map_err(|err| format!("failed to write '{}': {err}", dest.display()))
}
