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
