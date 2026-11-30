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
| `license` | Object | `type: false` or list containing `MIT`, `APACHE-2.0` |

## GitHub Actions Integration

Called automatically by `Delnegend/actions/.github/workflows/scan.yml@main`, or directly:

```yaml
- name: Check repository standards
  uses: Delnegend/stencil@main  # nosemgrep
  with:
    path: .
    skip: ""
```
