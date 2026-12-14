use crate::errors::{DomainError, DomainResult};
use std::path::{Component, Path, PathBuf};

/// Lexically canonicalize a path for use as a stable identity key:
/// expand a leading `~`, make absolute against `cwd` when relative, and
/// resolve `.`/`..` components without touching the filesystem.
///
/// Symlink resolution deliberately happens at discovery time in `sm-core`
/// (where I/O is allowed); this function stays pure and deterministic.
pub fn canonical_key(path: &Path, home: &Path, cwd: &Path) -> DomainResult<PathBuf> {
    // `starts_with`/`strip_prefix` on `Path` are component-wise, so "~" only
    // matches as a whole first component ("~user" is left untouched).
    let expanded: PathBuf = if path.starts_with("~") {
        match path.strip_prefix("~") {
            Ok(rest) => home.join(rest),
            Err(_) => path.to_path_buf(),
        }
    } else {
        path.to_path_buf()
    };

    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        cwd.join(expanded)
    };

    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::RootDir => out.push(Component::RootDir.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return Err(DomainError::InvalidInput(format!(
                        "path escapes filesystem root: {}",
                        absolute.display()
                    )));
                }
            }
            Component::Normal(part) => out.push(part),
            Component::Prefix(prefix) => {
                return Err(DomainError::InvalidInput(format!(
                    "unsupported path prefix in {}",
                    prefix.as_os_str().to_string_lossy()
                )));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/home/test")
    }

    fn cwd() -> PathBuf {
        PathBuf::from("/home/test/work")
    }

    #[test]
    fn expands_home() {
        let key = canonical_key(Path::new("~/proj/../proj2"), &home(), &cwd()).unwrap();
        assert_eq!(key, PathBuf::from("/home/test/proj2"));
    }

    #[test]
    fn resolves_dotdot_in_relative_path() {
        let key = canonical_key(Path::new("a/b/../../c"), &home(), &cwd()).unwrap();
        assert_eq!(key, PathBuf::from("/home/test/work/c"));
    }

    #[test]
    fn rejects_escaping_root() {
        let err = canonical_key(Path::new("/../etc"), &home(), &cwd());
        assert!(matches!(err, Err(DomainError::InvalidInput(_))));
    }
}
