# Development

## Prerequisites

- Rust 1.100+ (with `clippy` and `rustfmt`)
- `just` command runner

## Local Workflow

Run formatting, strict Clippy lints, integration tests, and build verification:

```bash
just check
```

Verify `stencil` against itself (dogfooding):

```bash
cargo run --locked -- sync
cargo run --locked -- check
```

## Releases

Releases are driven by [Delnegend/actions](https://github.com/Delnegend/actions) via `.github/workflows/release.yml` using the `just version get|set` contract.
