<div align="center">

# Stencil

**Opinionated Rust CLI and GitHub Action that scaffolds, syncs, and validates repository facades, Rust/Bun configs, and doc standards.**

[![CI](https://github.com/Delnegend/stencil/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Delnegend/stencil/actions/workflows/ci.yml)
[![Release](https://badgers.space/github/release/Delnegend/stencil?corner_radius=0&color=ea7233)](https://github.com/Delnegend/stencil/releases)
[![License](https://badgers.space/badge/license/MIT%20%7C%20Apache-2.0/007ec6?corner_radius=0)](LICENSE-MIT)

</div>

---

## Quick Start

```bash
# 1. Install
brew install Delnegend/tap/stencil

# 2. Sync managed files (README.md, LICENSE*, clippy.toml, .cargo/config.toml, Cargo.toml, bunfig.toml)
stencil sync

# 3. Verify all repo standards without modifying files (local & CI)
stencil check

# 4. Scaffold a brand-new Rust project (add --workspace for a multi-crate workspace)
stencil init rust my-project
```

## Highlights

- **One source of truth**: Generates `README.md` and `LICENSE*` from `README.yml` with strict schema validation and automatic UTC year stamping.
- **Comment-preserving config sync**: Syncs `clippy.toml`, `.cargo/config.toml`, `Cargo.toml` lints/release profile, and `bunfig.toml` quarantine in place via `toml_edit`.
- **One local and CI check**: Catches facade drift, Rust/Bun config violations, unlinked `docs/*.md` files, and em dashes before you push.
- **Day-0 Rust scaffolding**: `stencil init rust` creates a ready-to-check single-crate or workspace repo wired to `Delnegend/actions`.

## Documentation

- **[Architecture](docs/architecture.md)**: Module layout, strict YAML/TOML policy engine, and drift detection pipeline.
- **[Development](docs/development.md)**: Building with Rust, running `just check`, and testing against the fleet.
- **[Deployment](docs/deployment.md)**: Installation via Homebrew tap, prebuilt release binaries, and GitHub Action integration.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
