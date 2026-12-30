//! Recursive file scanning.

#[cfg(test)]
mod tests {
    use super::scan_files;
    use std::fs;
    use tempfile::TempDir;

    fn write(path: &std::path::Path, body: &str) {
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
        write(&dir.path().join("x").join("y").join("deep.txt"), "d");
        write(&dir.path().join("top.txt"), "t");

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
}
