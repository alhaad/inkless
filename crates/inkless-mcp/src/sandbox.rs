//! Path sandboxing policy for `inkless-mcp` read/write operations.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// Restricts filesystem reads and writes to configured root directories when non-empty.
///
/// When `roots` is empty, normal filesystem access is allowed. When one or more roots are
/// configured (via `--root <dir>` or `INKLESS_MCP_ROOT`), every read/write target is
/// canonicalized (including existing ancestors and symlinks) and rejected if it escapes
/// outside all configured roots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathPolicy {
    pub roots: Vec<PathBuf>,
}

impl PathPolicy {
    /// Creates an unrestricted path policy (`roots` empty).
    pub fn unrestricted() -> Self {
        Self { roots: Vec::new() }
    }

    /// Creates a policy combining explicit CLI `--root` directories with the `INKLESS_MCP_ROOT`
    /// environment variable (if set).
    pub fn from_roots_and_env(mut roots: Vec<PathBuf>) -> Self {
        if let Ok(env_val) = std::env::var("INKLESS_MCP_ROOT") {
            let sep = if cfg!(windows) { ';' } else { ':' };
            for part in env_val.split(sep) {
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    roots.push(PathBuf::from(trimmed));
                }
            }
        }
        Self { roots }
    }

    /// Resolves and validates a path for reading.
    pub fn resolve_read(&self, path: impl AsRef<Path>) -> Result<PathBuf, String> {
        self.resolve(path.as_ref(), false)
    }

    /// Resolves and validates a path for writing (allows non-existent leaf/subdirectories).
    pub fn resolve_write(&self, path: impl AsRef<Path>) -> Result<PathBuf, String> {
        self.resolve(path.as_ref(), true)
    }

    fn resolve(&self, raw: &Path, is_write: bool) -> Result<PathBuf, String> {
        if self.roots.is_empty() {
            return Ok(raw.to_path_buf());
        }

        let canon_roots: Vec<PathBuf> = self
            .roots
            .iter()
            .map(|r| normalize_root(r))
            .collect::<Result<Vec<_>, _>>()?;

        let candidate = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            let cwd = std::env::current_dir()
                .ok()
                .and_then(|c| fs::canonicalize(&c).ok());
            if let Some(c) = cwd.filter(|c| canon_roots.iter().any(|r| c.starts_with(r))) {
                c.join(raw)
            } else {
                canon_roots[0].join(raw)
            }
        };

        let resolved = resolve_with_symlinks(&candidate, 0)?;

        if !canon_roots.iter().any(|root| resolved.starts_with(root)) {
            let mode = if is_write { "write" } else { "read" };
            return Err(format!(
                "path '{}' rejected for {mode}: escapes configured sandbox root(s)",
                raw.display()
            ));
        }

        Ok(resolved)
    }
}

fn normalize_root(root: &Path) -> Result<PathBuf, String> {
    let abs = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("failed to resolve current directory: {e}"))?
            .join(root)
    };
    if let Ok(canon) = fs::canonicalize(&abs) {
        return Ok(canon);
    }
    resolve_with_symlinks(&abs, 0)
}

/// Resolves an absolute path component-by-component, following symlinks (even dangling ones)
/// and collapsing `.` / `..` so non-existent output paths cannot escape a sandbox root.
fn resolve_with_symlinks(abs_path: &Path, symlink_depth: usize) -> Result<PathBuf, String> {
    if symlink_depth > 32 {
        return Err(format!(
            "too many levels of symbolic links while resolving '{}'",
            abs_path.display()
        ));
    }

    let mut resolved = PathBuf::new();
    for comp in abs_path.components() {
        match comp {
            Component::Prefix(p) => resolved.push(p.as_os_str()),
            Component::RootDir => resolved.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if let Ok(canon) = fs::canonicalize(&resolved) {
                    resolved = canon;
                }
                resolved.pop();
            }
            Component::Normal(seg) => {
                resolved.push(seg);
                if let Ok(meta) = fs::symlink_metadata(&resolved) {
                    if meta.file_type().is_symlink() {
                        if let Ok(canon) = fs::canonicalize(&resolved) {
                            resolved = canon;
                        } else {
                            // Dangling symlink: resolve link target relative to parent.
                            let target = fs::read_link(&resolved).map_err(|e| {
                                format!("failed to inspect symlink '{}': {e}", resolved.display())
                            })?;
                            let next = if target.is_absolute() {
                                target
                            } else {
                                resolved
                                    .parent()
                                    .unwrap_or_else(|| Path::new("/"))
                                    .join(target)
                            };
                            resolved = resolve_with_symlinks(&next, symlink_depth + 1)?;
                        }
                    } else if let Ok(canon) = fs::canonicalize(&resolved) {
                        resolved = canon;
                    }
                }
            }
        }
    }
    Ok(resolved)
}
