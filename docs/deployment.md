# Deployment & Configuration

## Installation

### Homebrew (Linux & macOS)

```bash
brew tap Delnegend/tap
brew install stencil
```

### From GitHub Release Binary

Download the static Linux binary from [GitHub Releases](https://github.com/Delnegend/stencil/releases/latest):

```bash
URL=$(curl -fsSL https://api.github.com/repos/Delnegend/stencil/releases/latest | grep -o 'https://[^"]*x86_64-unknown-linux-musl\.tar\.xz' | head -n1)
curl -fsSL -o stencil.tar.xz "$URL" && tar -xJf stencil.tar.xz --strip-components=1
```

## Configuration Specification

Facade settings live in `README.yml` at the project root (validated against `README.schema.json`):

| Key | Type | Description |
| --- | --- | --- |
| `$schema` | String | Path or URL to `README.schema.json` |
| `name` | String | Project display name |
| `repo` | String | GitHub repository slug (`owner/repo`) |
| `tagline` | String | One-line bold summary beneath the title |
| `badges` | Object | `ci`, `release`, `license`, and optional `custom` badges |
| `quick_start` | String | Sub-60s install and run steps |
| `highlights` | List | User-facing outcome bullet points |
| `documentation` | Object | Required links: `architecture`, `development`, `deployment` |
| `upstream` | Object | Optional credit for the original repository |
| `license` | Object | `type: false`, a list containing `MIT` and/or `APACHE-2.0`, or `type: custom` |

For a port or fork, set `upstream` in `README.yml` and run `stencil sync`:

```yaml
upstream:
  name: Original Project
  url: https://github.com/owner/original-project
  relationship: port
```

Stencil adds an **Upstream** section before **License**. Set `relationship` to
`port` or `fork`, or leave it out for “This project is based on …”. Omit
`upstream` entirely if there is no original repository to credit.

### Custom licenses

Commit a non-empty UTF-8 license file beside `README.yml`, then configure it:

```yaml
license:
  type: custom
  file: LICENSE
  name: Example Project License
```

`stencil sync` links to the file without modifying it. Both `stencil check`
and `stencil sync` reject a missing, blank, or symlinked file. Omit `name`
to display “Custom license”. Use `text` only to replace the README license
paragraph, not to supply the legal terms.
Choose a plain filename that Stencil does not already manage, such as
`LICENSE`, `LICENSE.md`, or `COPYING`.

## GitHub Actions Integration

Called automatically by `Delnegend/actions/.github/workflows/scan.yml@main`, or directly:

```yaml
- name: Check repository standards
  uses: Delnegend/stencil@main  # nosemgrep
  with:
    path: .
    skip: ""
```
