mod cli;
mod facade;
mod git;
mod init;
mod policy;
mod report;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;

use crate::cli::{CheckArgs, Cli, Command, InitKind, SyncArgs};
use crate::report::{Reporter, ResolvedFormat};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Some(Command::Sync(args)) => run_sync(&args),
        Some(Command::Check(args)) => run_check(&args),
        Some(Command::Init(args)) => match args.kind {
            InitKind::Rust(rust_args) => init::init_rust(&rust_args),
        },
        None => {
            let path = cli.path.unwrap_or_else(|| PathBuf::from("."));
            run_sync(&SyncArgs { path })
        }
    };

    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn resolve_root(path: &Path) -> Result<(PathBuf, Option<PathBuf>), String> {
    let metadata = std::fs::metadata(path)
        .map_err(|err| format!("cannot access '{}': {err}", path.display()))?;
    if metadata.is_dir() {
        let canonical = path
            .canonicalize()
            .map_err(|err| format!("cannot resolve '{}': {err}", path.display()))?;
        Ok((canonical, None))
    } else {
        if std::fs::symlink_metadata(path)
            .map_err(|err| format!("cannot access '{}': {err}", path.display()))?
            .file_type()
            .is_symlink()
        {
            return Err(format!(
                "facade file '{}' must not be a symlink",
                path.display()
            ));
        }
        let canonical_file = path
            .canonicalize()
            .map_err(|err| format!("cannot resolve '{}': {err}", path.display()))?;
        let parent = canonical_file
            .parent()
            .ok_or_else(|| format!("path '{}' has no parent directory", path.display()))?
            .to_path_buf();
        Ok((parent, Some(canonical_file)))
    }
}

fn run_sync(args: &SyncArgs) -> Result<bool, String> {
    let (root, explicit_facade) = resolve_root(&args.path)?;
    let mut actions = Vec::new();

    if let Some(facade_file) = explicit_facade {
        let written = facade::sync_facade_file(&facade_file)?;
        actions.extend(written);
    } else {
        if let Some(facade_file) = facade::find_facade_file(&root) {
            let written = facade::sync_facade_file(&facade_file)?;
            actions.extend(written);
        }
        let tracked = git::discover_tracked(&root)?;
        actions.extend(policy::rust::sync_rust(&root, &tracked)?);
        actions.extend(policy::bun::sync_bun(&root, &tracked)?);
    }

    if actions.is_empty() {
        println!("Everything is already in sync.");
    } else {
        for item in actions {
            println!("Synced {item}");
        }
    }
    Ok(true)
}

fn parse_skips(raw: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for entry in raw {
        for part in entry.split(|c: char| c == ',' || c.is_whitespace()) {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                out.insert(trimmed.to_string());
            }
        }
    }
    out
}

fn run_check(args: &CheckArgs) -> Result<bool, String> {
    let (root, explicit_facade) = resolve_root(&args.path)?;
    let skips = parse_skips(&args.skip);
    let format = ResolvedFormat::resolve(args.format);
    let mut reporter = Reporter::new(&root, format);

    if let Some(facade_file) = explicit_facade {
        if !skips.contains("facade") {
            facade::check_facade_file(&facade_file, &mut reporter);
        }
    } else {
        let tracked = git::discover_tracked(&root)?;

        if !skips.contains("facade") {
            facade::check_facade_dir(&root, &mut reporter);
        }
        if !skips.contains("config-policy") {
            policy::rust::check_rust(&root, &tracked, &mut reporter);
            policy::bun::check_bun(&tracked, &mut reporter);
        }
        if !skips.contains("docs-references") {
            policy::docs::check_docs_references(&root, &mut reporter);
        }
        if !skips.contains("emdash") {
            policy::emdash::check_emdash(&tracked, &mut reporter);
        }
    }

    if reporter.error_count() == 0 {
        println!("All stencil checks passed.");
        Ok(true)
    } else {
        Ok(false)
    }
}
