//! Stable file fingerprint keys.

/// Returns a canonical key for a path: forward slashes, lowercased ASCII
/// letters, no duplicate separators. The key is what the index stores and what
/// change detection compares, so Windows and POSIX forms of the same file
/// collapse to one fingerprint.
pub fn fingerprint_key(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_slash = false;
    for ch in path.chars() {
        let normalized = match ch {
            '\\' => '/',
            other => other,
        };
        let normalized = if normalized.is_ascii_alphabetic() {
            normalized.to_ascii_lowercase()
        } else {
            normalized
        };
        if normalized == '/' {
            if prev_slash {
                continue;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
        out.push(normalized);
    }
    while out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::fingerprint_key;

    #[test]
    fn windows_separators_and_case_become_canonical() {
        assert_eq!(
            fingerprint_key("C:\\Users\\You\\file.txt"),
            "c:/users/you/file.txt"
        );
    }

    #[test]
    fn duplicate_slashes_collapse() {
        assert_eq!(fingerprint_key("a///b//c"), "a/b/c");
    }

    #[test]
    fn trailing_slash_is_stripped_but_root_is_kept() {
        assert_eq!(fingerprint_key("a/b/"), "a/b");
        assert_eq!(fingerprint_key("/"), "/");
        assert_eq!(fingerprint_key("c:/"), "c:");
    }
}
