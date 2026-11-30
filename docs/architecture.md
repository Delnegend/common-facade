# Architecture

`stencil` is a standalone Rust CLI and composite GitHub Action that keeps repository facades, language configuration policies, and Rust starter templates consistent across a multi-repo fleet.

## Pipeline

1. **Facade (`src/facade/`)**: Parses `README.yml` with strict unknown-field rejection (`serde-saphyr`), generates `README.md` and `LICENSE*` files, and checks on-disk drift.
2. **Policy Engine (`src/policy/`)**:
   - **Rust (`rust.rs`)**: Enforces and syncs `clippy.toml`, `.cargo/config.toml` (14-day publish quarantine), `[profile.release]`, and strict `[lints.clippy]` / `[workspace.lints.clippy]` across single-crate and workspace repos using `cargo metadata --offline` and `toml_edit`.
   - **Bun (`bun.rs`)**: Enforces and syncs `bunfig.toml` `[install].minimumReleaseAge >= 1209600` beside every tracked `bun.lock` or `bun.lockb`.
   - **Docs references (`docs.rs`)**: Ensures every `docs/**/*.md` file is linked from `README.md`.
   - **Em dashes (`emdash.rs`)**: Rejects `U+2014` in tracked text files.
3. **Scaffolder (`src/init/`)**: `stencil init rust [--workspace]` writes a Day-0 Rust repository (`Cargo.toml`, `clippy.toml`, `.cargo/config.toml`, `.justfile`, `.github/workflows/`, `README.yml`, and `docs/`) and generates `README.md` and `LICENSE*`.

## Module Structure

- `src/main.rs` & `src/cli.rs`: `clap` entrypoint dispatching `sync` (default), `check`, and `init rust`.
- `src/git.rs`: Tracked file discovery via `git ls-files --stage -z` with filesystem fallback.
- `src/report.rs`: Human-readable and GitHub Actions (`::error`/`::notice`) reporting.
