use std::path::Path;
use std::process::{Command, Output};

use tempfile::TempDir;

fn stencil_bin() -> &'static str {
    env!("CARGO_BIN_EXE_stencil")
}

fn run_stencil(root: &Path, args: &[&str]) -> Output {
    Command::new(stencil_bin())
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .args(args)
        .output()
        .expect("failed to execute stencil")
}

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .expect("failed to run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_file(root: &Path, rel: &str, content: &str) {
    let dest = root.join(rel);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(dest, content).unwrap();
}

fn sample_readme_yml() -> &'static str {
    r#"$schema: "https://raw.githubusercontent.com/Delnegend/stencil/main/README.schema.json"

name: Demo
repo: Delnegend/demo
tagline: "Sample project for integration tests."

badges:
  ci: true
  release: true
  license: true

quick_start: |
  ```bash
  demo --help
  ```

highlights:
  - "**Fast**: Zero-overhead CLI."

documentation:
  architecture: "Core modules."
  development: "Building and testing."
  deployment: "Installation steps."

license:
  type:
    - MIT
    - APACHE-2.0
  holder: "Delnegend"
"#
}

fn setup_git_repo() -> TempDir {
    let tmp = TempDir::new().unwrap();
    git(tmp.path(), &["init", "-q"]);
    tmp
}

#[test]
fn facade_sync_and_check_roundtrip() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "docs/architecture.md", "# Arch\n");
    write_file(tmp.path(), "docs/development.md", "# Dev\n");
    write_file(tmp.path(), "docs/deployment.md", "# Deploy\n");

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );
    assert!(tmp.path().join("README.md").is_file());
    assert!(tmp.path().join("LICENSE-MIT").is_file());
    assert!(tmp.path().join("LICENSE-APACHE").is_file());

    git(tmp.path(), &["add", "-A"]);

    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    // Drift detection
    write_file(tmp.path(), "README.md", "# tampered\n");
    let drift = run_stencil(tmp.path(), &["check"]);
    assert!(!drift.status.success());
    assert!(String::from_utf8_lossy(&drift.stderr).contains("README.md"));
}

#[test]
fn facade_rejects_unknown_fields_and_license_year() {
    let tmp = setup_git_repo();
    let with_year = format!("{}  year: 2024\n", sample_readme_yml());
    write_file(tmp.path(), "README.yml", &with_year);
    let out = run_stencil(tmp.path(), &["check", "--skip", "docs-references,emdash"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("license.year"));

    let with_unknown = format!("{}\nextra_field: nope\n", sample_readme_yml());
    write_file(tmp.path(), "README.yml", &with_unknown);
    let out = run_stencil(tmp.path(), &["check", "--skip", "docs-references,emdash"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("extra_field"));
}

#[test]
fn rust_sync_auto_patches_cargo_toml_preserving_comments() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"# Keep this top comment
[package]
name = "demo"
version = "0.1.0"
edition = "2024"

# Keep dependency comments too
[dependencies]

[profile.release]
strip = false
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn ok() {}\n");
    git(tmp.path(), &["add", "-A"]);

    // Before sync, check must fail on missing configs and weak Cargo.toml
    let before = run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"]);
    assert!(!before.status.success());

    // Sync writes clippy.toml, .cargo/config.toml, and patches Cargo.toml
    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );

    let patched = std::fs::read_to_string(tmp.path().join("Cargo.toml")).unwrap();
    assert!(patched.contains("# Keep this top comment"));
    assert!(patched.contains("# Keep dependency comments too"));
    assert!(patched.contains("lto = \"thin\""));
    assert!(patched.contains("codegen-units = 1"));
    assert!(patched.contains("strip = true"));
    assert!(patched.contains("unwrap_used = \"deny\""));
    assert!(!tmp.path().join("Cargo.lock").exists());

    git(tmp.path(), &["add", "-A"]);
    let after = run_stencil(tmp.path(), &["check"]);
    assert!(
        after.status.success(),
        "check after sync failed: stdout={} stderr={}",
        String::from_utf8_lossy(&after.stdout),
        String::from_utf8_lossy(&after.stderr)
    );

    // Sync is idempotent
    let second = run_stencil(tmp.path(), &["sync"]);
    assert!(second.status.success());
    assert!(String::from_utf8_lossy(&second.stdout).contains("already in sync"));
}

#[test]
fn rust_workspace_sync_and_check() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n",
    );
    write_file(
        tmp.path(),
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "crates/a/src/lib.rs", "pub fn a() {}\n");
    write_file(
        tmp.path(),
        "crates/b/Cargo.toml",
        "[package]\nname = \"b\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "crates/b/src/lib.rs", "pub fn b() {}\n");
    git(tmp.path(), &["add", "-A"]);

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(
        sync.status.success(),
        "workspace sync failed: {}",
        String::from_utf8_lossy(&sync.stderr)
    );

    git(tmp.path(), &["add", "-A"]);
    let check = run_stencil(tmp.path(), &["check"]);
    assert!(
        check.status.success(),
        "workspace check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );

    let member_a = std::fs::read_to_string(tmp.path().join("crates/a/Cargo.toml")).unwrap();
    assert!(member_a.contains("workspace = true"));
}

#[test]
fn rust_policy_catches_bad_priorities_and_untracked_files() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"

[lints.clippy]
pedantic = { level = "deny", priority = 0 }
nursery = { level = "deny", priority = -1 }
unwrap_used = "allow"
expect_used = { level = "deny", priority = -1 }

[profile.release]
opt-level = 2
lto = false
codegen-units = 2
strip = false
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn x() {}\n");
    git(
        tmp.path(),
        &["add", "Cargo.toml", "src/lib.rs", "README.yml"],
    );

    let out = run_stencil(
        tmp.path(),
        &[
            "check",
            "--skip",
            "facade,docs-references",
            "--format",
            "github",
        ],
    );
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("clippy.toml"));
    assert!(stdout.contains(".cargo/config.toml"));
    assert!(stdout.contains("profile.release.opt-level"));
    assert!(stdout.contains("profile.release.lto"));
    assert!(stdout.contains("profile.release.codegen-units"));
    assert!(stdout.contains("profile.release.strip"));
    assert!(stdout.contains("lints.clippy.pedantic"));
    assert!(stdout.contains("lints.clippy.unwrap_used"));
    assert!(stdout.contains("lints.clippy.expect_used.priority"));
}

#[test]
fn bun_sync_and_check_policy() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "frontend/bun.lock", "{}");
    git(tmp.path(), &["add", "-A"]);

    let before = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(!before.status.success());
    assert!(String::from_utf8_lossy(&before.stderr).contains("frontend/bunfig.toml"));

    let sync = run_stencil(tmp.path(), &["sync"]);
    assert!(sync.status.success());

    git(tmp.path(), &["add", "-A"]);
    let after = run_stencil(tmp.path(), &["check"]);
    assert!(
        after.status.success(),
        "bun check failed: {}",
        String::from_utf8_lossy(&after.stderr)
    );
}

#[test]
fn quarantine_age_boundaries_and_sync_preservation() {
    let tmp = setup_git_repo();
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn ok() {}\n");
    write_file(tmp.path(), "bun.lock", "{}");
    git(tmp.path(), &["add", "-A"]);
    assert!(run_stencil(tmp.path(), &["sync"]).status.success());
    git(tmp.path(), &["add", "-A"]);

    for age in [
        "7 days",
        "14 days",
        "1 week",
        "2 weeks",
        "168 hours",
        "1 month",
        "604800 seconds",
    ] {
        let cargo = format!(
            "[registry]\nglobal-min-publish-age = \"{age}\"\n[resolver]\nincompatible-publish-age = \"deny\"\n"
        );
        write_file(tmp.path(), ".cargo/config.toml", &cargo);
        write_file(
            tmp.path(),
            "bunfig.toml",
            "[install]\nminimumReleaseAge = 604800\n",
        );
        assert!(
            run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(".cargo/config.toml")).unwrap(),
            cargo
        );
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("bunfig.toml")).unwrap(),
            "[install]\nminimumReleaseAge = 604800\n"
        );
    }

    for age in ["6 days", "7d", "168hours", "-7 days", "7 days extra"] {
        write_file(
            tmp.path(),
            ".cargo/config.toml",
            &format!(
                "[registry]\nglobal-min-publish-age = \"{age}\"\n[resolver]\nincompatible-publish-age = \"deny\"\n"
            ),
        );
        assert!(
            !run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert!(
            std::fs::read_to_string(tmp.path().join(".cargo/config.toml"))
                .unwrap()
                .contains("14 days")
        );
    }
    for age in ["604799", "true", "\"604800\""] {
        write_file(
            tmp.path(),
            "bunfig.toml",
            &format!("[install]\nminimumReleaseAge = {age}\n"),
        );
        assert!(
            !run_stencil(tmp.path(), &["check", "--skip", "facade,docs-references"])
                .status
                .success(),
            "age {age}"
        );
        assert!(run_stencil(tmp.path(), &["sync"]).status.success());
        assert!(
            std::fs::read_to_string(tmp.path().join("bunfig.toml"))
                .unwrap()
                .contains("1209600")
        );
    }
}

#[test]
fn docs_references_and_emdash_checks() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(tmp.path(), "docs/architecture.md", "# Arch\n");
    write_file(tmp.path(), "docs/development.md", "# Dev\n");
    write_file(tmp.path(), "docs/deployment.md", "# Deploy\n");
    write_file(tmp.path(), "docs/orphan.md", "# Unlinked\n");
    write_file(tmp.path(), "notes.txt", "hello \u{2014} world\n");

    let _ = run_stencil(tmp.path(), &["sync"]);
    git(tmp.path(), &["add", "-A"]);

    let out = run_stencil(tmp.path(), &["check"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Missing reference to docs/orphan.md"));
    assert!(stderr.contains("em dash found"));
}

#[test]
fn init_rust_single_crate_and_workspace_pass_stencil_check() {
    for (workspace, dir_name) in [(false, "my-cli"), (true, "my-ws")] {
        let tmp = TempDir::new().unwrap();
        let project_dir = tmp.path().join(dir_name);
        let dir_str = project_dir.to_string_lossy().into_owned();
        let mut args = vec!["init", "rust", &dir_str];
        if workspace {
            args.push("--workspace");
        }
        let init_out = run_stencil(tmp.path(), &args);
        assert!(
            init_out.status.success(),
            "init failed: {}",
            String::from_utf8_lossy(&init_out.stderr)
        );

        git(&project_dir, &["init", "-q"]);
        git(&project_dir, &["add", "-A"]);

        let check_out = run_stencil(&project_dir, &["check"]);
        assert!(
            check_out.status.success(),
            "check on initialized repo ({dir_name}) failed: stdout={} stderr={}",
            String::from_utf8_lossy(&check_out.stdout),
            String::from_utf8_lossy(&check_out.stderr)
        );
    }
}

#[test]
fn init_protects_generated_files_and_rejects_invalid_names() {
    for file in ["README.md", "LICENSE-MIT", "LICENSE-APACHE"] {
        let tmp = TempDir::new().unwrap();
        write_file(tmp.path(), file, "keep me\n");
        let out = run_stencil(tmp.path(), &["init", "rust", ".", "--name", "demo"]);
        assert!(!out.status.success(), "init overwrote {file}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(file)).unwrap(),
            "keep me\n"
        );
        assert!(!tmp.path().join("Cargo.toml").exists());
    }
    for name in ["../escape", "bad/name", "bad name"] {
        let tmp = TempDir::new().unwrap();
        let out = run_stencil(
            tmp.path(),
            &["init", "rust", ".", "--workspace", "--name", name],
        );
        assert!(!out.status.success(), "accepted name {name:?}");
        assert!(!tmp.path().join("Cargo.toml").exists());
    }
}

#[test]
fn init_lockfile_is_usable_offline() {
    for workspace in [false, true] {
        let tmp = TempDir::new().unwrap();
        let mut args = vec!["init", "rust", ".", "--name", "demo"];
        if workspace {
            args.push("--workspace");
        }
        let out = run_stencil(tmp.path(), &args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(tmp.path().join("Cargo.lock").is_file());
        let cargo = Command::new("cargo")
            .current_dir(tmp.path())
            .args(["metadata", "--offline", "--locked", "--format-version", "1"])
            .output()
            .unwrap();
        assert!(
            cargo.status.success(),
            "{}",
            String::from_utf8_lossy(&cargo.stderr)
        );
    }
}

#[cfg(unix)]
#[test]
fn init_rejects_symlinked_generated_directory() {
    use std::os::unix::fs::symlink;
    let tmp = TempDir::new().unwrap();
    let outside = TempDir::new().unwrap();
    symlink(outside.path(), tmp.path().join("src")).unwrap();
    let out = run_stencil(
        tmp.path(),
        &["init", "rust", ".", "--name", "demo", "--force"],
    );
    assert!(!out.status.success());
    assert!(!outside.path().join("main.rs").exists());
}

#[test]
fn facade_rejects_unsafe_license_filenames() {
    for filename in ["../escape", "nested/LICENSE", "README.md", "README.yml"] {
        let tmp = setup_git_repo();
        let config = sample_readme_yml().replace("    - MIT\n    - APACHE-2.0", "    - MIT")
            + &format!("  filename: \"{filename}\"\n");
        write_file(tmp.path(), "README.yml", &config);
        let out = run_stencil(tmp.path(), &["sync"]);
        assert!(!out.status.success(), "accepted filename {filename}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join("README.yml")).unwrap(),
            config
        );
    }
}

#[cfg(unix)]
#[test]
fn facade_rejects_symlinked_output() {
    use std::os::unix::fs::symlink;
    let tmp = setup_git_repo();
    let outside = TempDir::new().unwrap();
    write_file(outside.path(), "license", "keep me\n");
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    symlink(
        outside.path().join("license"),
        tmp.path().join("LICENSE-MIT"),
    )
    .unwrap();
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(!out.status.success());
    assert_eq!(
        std::fs::read_to_string(outside.path().join("license")).unwrap(),
        "keep me\n"
    );
}

#[test]
fn facade_multiple_holders_and_custom_apache_badge() {
    let tmp = setup_git_repo();
    let config = sample_readme_yml()
        .replace("    - MIT\n    - APACHE-2.0", "    - APACHE-2.0")
        .replace(
            "holder: \"Delnegend\"",
            "holder: [\"Alice Example\", \"Bob Example\"]",
        )
        + "  filename: COPYING-APACHE\n";
    write_file(tmp.path(), "README.yml", &config);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let license = std::fs::read_to_string(tmp.path().join("COPYING-APACHE")).unwrap();
    assert!(license.contains("Alice Example") && license.contains("Bob Example"));
    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
    assert!(readme.contains("](COPYING-APACHE)"));
}

#[test]
fn sync_preserves_inline_toml_and_forbid_priority() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        r#"[package]
name = "demo"
version = "0.1.0"
edition = "2024"


[lints.clippy]
pedantic = { level = "deny", priority = -2 }
nursery = { level = "deny", priority = -2 }
unwrap_used = { level = "forbid", priority = -2 }
custom_lint = "warn"

[profile]
release = { debug = true }
"#,
    );
    write_file(tmp.path(), "src/lib.rs", "pub fn demo() {}\n");
    write_file(tmp.path(), "frontend/bun.lock", "{}");
    write_file(
        tmp.path(),
        "frontend/bunfig.toml",
        "install = { minimumReleaseAge = 1, exact = true }\n",
    );
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cargo = std::fs::read_to_string(tmp.path().join("Cargo.toml")).unwrap();
    assert!(cargo.contains("custom_lint") && cargo.contains("debug = true"));
    assert!(cargo.contains("forbid") && cargo.contains("-2"));
    let bun = std::fs::read_to_string(tmp.path().join("frontend/bunfig.toml")).unwrap();
    assert!(bun.contains("exact = true") && bun.contains("minimumReleaseAge"));
}

#[test]
fn workspace_sync_preserves_member_lints() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", sample_readme_yml());
    write_file(
        tmp.path(),
        "Cargo.toml",
        "[workspace]\nresolver = \"2\"\nmembers = [\"crates/a\"]\n",
    );
    write_file(
        tmp.path(),
        "crates/a/Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[lints.rust]\nunsafe_code = \"forbid\"\n",
    );
    write_file(tmp.path(), "crates/a/src/lib.rs", "pub fn a() {}\n");
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["sync"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let member = std::fs::read_to_string(tmp.path().join("crates/a/Cargo.toml")).unwrap();
    assert!(member.contains("unsafe_code") && member.contains("forbid"));
}

#[test]
fn skip_facade_and_docs_require_real_links() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "README.yml", "not: [valid facade\n");
    write_file(tmp.path(), "README.md", "Mention docs/guide.md in prose.\n");
    write_file(tmp.path(), "docs/guide.md", "# Guide\n");
    git(tmp.path(), &["add", "-A"]);
    let out = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("docs/guide.md"));
    write_file(tmp.path(), "README.md", "[Guide](docs/guide.md)\n");
    let out = run_stencil(tmp.path(), &["check", "--skip", "facade"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn github_annotations_use_workspace_relative_nested_paths() {
    let tmp = setup_git_repo();
    write_file(tmp.path(), "nested/notes.txt", "bad \u{2014} dash\n");
    git(tmp.path(), &["add", "-A"]);
    let out = Command::new(stencil_bin())
        .current_dir(tmp.path().join("nested"))
        .env("GITHUB_WORKSPACE", tmp.path())
        .args([
            "check",
            "--skip",
            "facade,config-policy,docs-references",
            "--format",
            "github",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("file=nested/notes.txt"));
}

#[cfg(unix)]
#[test]
fn emdash_reports_unreadable_files_and_does_not_block_on_fifo() {
    use std::os::unix::fs::symlink;
    let tmp = setup_git_repo();
    write_file(tmp.path(), "unreadable.txt", "original\n");
    write_file(tmp.path(), "pipe.txt", "original\n");
    git(tmp.path(), &["add", "-A"]);
    std::fs::remove_file(tmp.path().join("unreadable.txt")).unwrap();
    symlink("missing-target", tmp.path().join("unreadable.txt")).unwrap();
    std::fs::remove_file(tmp.path().join("pipe.txt")).unwrap();
    assert!(
        Command::new("mkfifo")
            .arg(tmp.path().join("pipe.txt"))
            .status()
            .unwrap()
            .success()
    );
    let out = Command::new("timeout")
        .current_dir(tmp.path())
        .env_remove("GITHUB_ACTIONS")
        .args([
            "5s",
            stencil_bin(),
            "check",
            "--skip",
            "facade,config-policy,docs-references",
        ])
        .output()
        .unwrap();
    assert_ne!(out.status.code(), Some(124), "check blocked on FIFO");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unreadable.txt"));
}
