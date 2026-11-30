use std::env;
use std::path::Path;

use crate::cli::OutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedFormat {
    Human,
    Github,
}

impl ResolvedFormat {
    #[must_use]
    pub fn resolve(format: OutputFormat) -> Self {
        match format {
            OutputFormat::Human => Self::Human,
            OutputFormat::Github => Self::Github,
            OutputFormat::Auto => {
                if env::var("GITHUB_ACTIONS").is_ok_and(|v| v == "true") {
                    Self::Github
                } else {
                    Self::Human
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct Reporter {
    root: std::path::PathBuf,
    format: ResolvedFormat,
    errors: usize,
}

impl Reporter {
    #[must_use]
    pub fn new(root: &Path, format: ResolvedFormat) -> Self {
        Self {
            root: root.to_path_buf(),
            format,
            errors: 0,
        }
    }

    pub fn error(&mut self, check: &str, path: Option<&Path>, message: &str) {
        self.errors = self.errors.saturating_add(1);
        match self.format {
            ResolvedFormat::Github => {
                if let Some(p) = path {
                    let rel = self.relative_posix(p);
                    println!(
                        "::error file={}::{}",
                        escape_gh(&rel, true),
                        escape_gh(message, false)
                    );
                } else {
                    println!("::error::{}", escape_gh(message, false));
                }
            }
            ResolvedFormat::Human => {
                if let Some(p) = path {
                    let rel = self.relative_posix(p);
                    eprintln!("error[{check}] {rel}: {message}");
                } else {
                    eprintln!("error[{check}]: {message}");
                }
            }
        }
    }

    pub fn notice(&self, check: &str, path: Option<&Path>, message: &str) {
        match self.format {
            ResolvedFormat::Github => {
                if let Some(p) = path {
                    let rel = self.relative_posix(p);
                    println!(
                        "::notice file={}::{}",
                        escape_gh(&rel, true),
                        escape_gh(message, false)
                    );
                } else {
                    println!("::notice::{}", escape_gh(message, false));
                }
            }
            ResolvedFormat::Human => {
                if let Some(p) = path {
                    let rel = self.relative_posix(p);
                    println!("notice[{check}] {rel}: {message}");
                } else {
                    println!("notice[{check}]: {message}");
                }
            }
        }
    }

    #[must_use]
    pub const fn error_count(&self) -> usize {
        self.errors
    }

    fn relative_posix(&self, path: &Path) -> String {
        let workspace = if self.format == ResolvedFormat::Github {
            env::var_os("GITHUB_WORKSPACE")
                .and_then(|workspace| std::fs::canonicalize(workspace).ok())
                .or_else(|| {
                    env::current_dir()
                        .ok()
                        .and_then(|dir| dir.canonicalize().ok())
                })
        } else {
            None
        };
        let base = workspace.as_deref().unwrap_or(&self.root);
        let display_path = path.strip_prefix(base).unwrap_or(path);
        display_path.to_string_lossy().replace('\\', "/")
    }
}

fn escape_gh(value: &str, property_value: bool) -> String {
    let mut out = value
        .replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A");
    if property_value {
        out = out.replace(':', "%3A").replace(',', "%2C");
    }
    out
}
