use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

/// A checked storage root. Every path handed out by [`Root::join`] stays inside it.
#[derive(Debug, Clone)]
pub struct Root(PathBuf);

impl Root {
    /// The root must be an existing directory. It is resolved to its real path.
    pub fn new(path: impl AsRef<Path>) -> Result<Root> {
        let real = fs::canonicalize(path.as_ref())?;
        if !real.is_dir() {
            return Err(Error::NotFound(real));
        }
        Ok(Root(real))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Joins a relative path to the root, refusing anything that could leave it.
    ///
    /// Rejected: empty paths, absolute paths, `..`, and paths whose existing
    /// part resolves (through a symbolic link) to somewhere outside the root,
    /// or whose final component is itself a symbolic link.
    pub fn join(&self, relative: &Path) -> Result<PathBuf> {
        let mut clean = PathBuf::new();
        for c in relative.components() {
            match c {
                Component::Normal(part) => clean.push(part),
                Component::CurDir => {}
                _ => return Err(Error::OutsideRoot(relative.to_path_buf())),
            }
        }
        if clean.as_os_str().is_empty() {
            return Err(Error::OutsideRoot(relative.to_path_buf()));
        }
        let full = self.0.join(&clean);
        // The deepest ancestor that exists must resolve inside the root.
        let mut probe = full.as_path();
        loop {
            match fs::symlink_metadata(probe) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() && probe == full.as_path() {
                        return Err(Error::OutsideRoot(relative.to_path_buf()));
                    }
                    let real = fs::canonicalize(probe)?;
                    if !real.starts_with(&self.0) {
                        return Err(Error::OutsideRoot(relative.to_path_buf()));
                    }
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => match probe.parent() {
                    Some(p) => probe = p,
                    None => return Err(Error::OutsideRoot(relative.to_path_buf())),
                },
                Err(e) => return Err(e.into()),
            }
        }
        Ok(full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aism-root-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn plain_and_nested_relative_paths_are_accepted() {
        let d = tmp("ok");
        let r = Root::new(&d).unwrap();
        let p = r.join(Path::new("a/b/c.jsonl")).unwrap();
        assert!(p.starts_with(r.path()) && p.ends_with("a/b/c.jsonl"));
        assert!(r.join(Path::new("./x")).unwrap().ends_with("x"));
        assert!(r.join(Path::new("日本語 名/x.txt")).is_ok());
    }

    #[test]
    fn parent_absolute_and_empty_paths_are_rejected() {
        let d = tmp("bad");
        let r = Root::new(&d).unwrap();
        for bad in ["../x", "a/../../x", "/etc/passwd", "", ".", "a/.."] {
            assert!(
                matches!(r.join(Path::new(bad)), Err(Error::OutsideRoot(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_missing_root_is_an_error() {
        assert!(Root::new("/no/such/aism/root").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_that_leave_the_root_are_rejected() {
        let d = tmp("link");
        let outside = tmp("link-outside");
        let r = Root::new(&d).unwrap();
        std::os::unix::fs::symlink(&outside, d.join("dir")).unwrap();
        assert!(matches!(
            r.join(Path::new("dir/new.txt")),
            Err(Error::OutsideRoot(_))
        ));
        fs::write(outside.join("f"), b"x").unwrap();
        std::os::unix::fs::symlink(outside.join("f"), d.join("file")).unwrap();
        assert!(matches!(
            r.join(Path::new("file")),
            Err(Error::OutsideRoot(_))
        ));
        // A file that is a link is refused even when it points inside the root.
        fs::write(d.join("target"), b"t").unwrap();
        std::os::unix::fs::symlink(d.join("target"), d.join("inner-link")).unwrap();
        assert!(matches!(
            r.join(Path::new("inner-link")),
            Err(Error::OutsideRoot(_))
        ));
        // A link that stays inside the root is fine as a directory.
        fs::create_dir(d.join("real")).unwrap();
        std::os::unix::fs::symlink(d.join("real"), d.join("alias")).unwrap();
        assert!(r.join(Path::new("alias/x.txt")).is_ok());
    }
}
