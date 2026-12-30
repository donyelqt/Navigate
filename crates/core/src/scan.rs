//! Recursive file scanning.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Returns every regular file under `root`, sorted by path.
///
/// Symlinks are skipped, not followed, including a symlinked root: a root
/// that is a symbolic link is rejected with `InvalidInput` instead of being
/// scanned. The root is depth 0 and a file directly inside it is depth 1,
/// so `max_depth` 0 returns no files and 1 returns the root's direct files.
/// Filesystem errors propagate to the caller; a missing root is an error,
/// not an empty result.
pub fn scan_files(root: &Path, max_depth: usize) -> io::Result<Vec<PathBuf>> {
    if fs::symlink_metadata(root)?.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "root must not be a symbolic link",
        ));
    }
    let mut files = Vec::new();
    walk(root, 0, max_depth, &mut files)?;
    files.sort();
    Ok(files)
}

fn walk(dir: &Path, depth: usize, max_depth: usize, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if depth < max_depth {
                walk(&entry.path(), depth + 1, max_depth, files)?;
            }
        } else if meta.is_file() && depth < max_depth {
            files.push(entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::scan_files;
    use std::fs;
    use tempfile::TempDir;

    fn write(path: impl AsRef<std::path::Path>, body: &str) {
        fs::write(path, body).expect("write fixture");
    }

    #[test]
    fn collects_files_recursively_and_sorts_them() {
        let dir = TempDir::new().expect("temp dir");
        write(dir.path().join("b.txt"), "b");
        write(dir.path().join("a.txt"), "a");
        fs::create_dir(dir.path().join("sub")).expect("mkdir");
        write(dir.path().join("sub").join("c.txt"), "c");

        let found = scan_files(dir.path(), 5).expect("scan");
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["a.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn respects_max_depth() {
        let dir = TempDir::new().expect("temp dir");
        fs::create_dir_all(dir.path().join("x").join("y")).expect("mkdir");
        write(dir.path().join("x").join("y").join("deep.txt"), "d");
        write(dir.path().join("top.txt"), "t");

        let shallow = scan_files(dir.path(), 1).expect("scan");
        assert_eq!(shallow.len(), 1);
        assert!(shallow[0].ends_with("top.txt"));

        let deep = scan_files(dir.path(), 5).expect("scan");
        assert_eq!(deep.len(), 2);
    }

    #[test]
    fn zero_depth_finds_nothing() {
        let dir = TempDir::new().expect("temp dir");
        write(dir.path().join("top.txt"), "t");
        assert!(scan_files(dir.path(), 0).expect("scan").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn skips_symlinks() {
        let dir = TempDir::new().expect("temp dir");
        write(dir.path().join("real.txt"), "r");
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("link.txt"))
            .expect("symlink");

        let found = scan_files(dir.path(), 5).expect("scan");
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("real.txt"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinked_root() {
        let dir = TempDir::new().expect("temp dir");
        write(dir.path().join("real.txt"), "r");
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(dir.path(), &link).expect("symlink");

        let err = scan_files(&link, 5).expect_err("symlinked root must be rejected");
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    }
}
