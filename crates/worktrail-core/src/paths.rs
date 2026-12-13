//! Paths as upstream handles them: text, joined with the system's separator (`node:path`).

pub const SEP: char = std::path::MAIN_SEPARATOR;

pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        return b.to_string();
    }
    if a.ends_with(SEP) { format!("{a}{b}") } else { format!("{a}{SEP}{b}") }
}

pub fn join_all(first: &str, rest: &[&str]) -> String {
    rest.iter().fold(first.to_string(), |so_far, part| join(&so_far, part))
}

pub fn basename(path: &str) -> &str {
    let trimmed = path.trim_end_matches(SEP);
    match trimmed.rfind(SEP) {
        Some(at) => &trimmed[at + 1..],
        None => trimmed,
    }
}

/// The folder above; a path with nothing above it is given back as it is.
pub fn dirname(path: &str) -> String {
    let trimmed = if path.len() > 1 { path.trim_end_matches(SEP) } else { path };
    match trimmed.rfind(SEP) {
        Some(0) => SEP.to_string(),
        Some(at) => trimmed[..at].to_string(),
        None => ".".to_string(),
    }
}

pub fn exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

pub fn is_dir(path: &str) -> bool {
    std::path::Path::new(path).is_dir()
}

/// The extension with its dot, as `extname`: "" when there is none or the name only starts with a dot.
pub fn extname(name: &str) -> &str {
    let base = basename(name);
    match base.rfind('.') {
        Some(at) if at > 0 => &base[at..],
        _ => "",
    }
}


pub fn is_absolute(path: &str) -> bool {
    std::path::Path::new(path).is_absolute()
}

/// `path.normalize`: "." and ".." taken out, one separator between the parts; a separator at the end stays.
pub fn normalize(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let absolute = path.starts_with(SEP);
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(SEP) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            other => parts.push(other),
        }
    }
    let mut out = parts.join(&SEP.to_string());
    if absolute {
        out.insert(0, SEP);
    }
    if out.is_empty() {
        return ".".to_string();
    }
    if path.ends_with(SEP) && !out.ends_with(SEP) {
        out.push(SEP);
    }
    out
}

/// `path.join` of two parts: joined, then normalized.
pub fn join_tidy(a: &str, b: &str) -> String {
    normalize(&join(a, b))
}

/// `path.resolve`: an absolute path without "." and "..", from the working folder when the path is not absolute.
pub fn resolve(path: &str) -> String {
    let full = if is_absolute(path) { path.to_string() } else { join(&std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), path) };
    let tidy = normalize(&full);
    if tidy.len() > 1 { tidy.trim_end_matches(SEP).to_string() } else { tidy }
}

/// `path.relative`: how to go from one folder to a path; "" when they are the same.
pub fn relative(from: &str, to: &str) -> String {
    let (from, to) = (resolve(from), resolve(to));
    let a: Vec<&str> = from.split(SEP).filter(|p| !p.is_empty()).collect();
    let b: Vec<&str> = to.split(SEP).filter(|p| !p.is_empty()).collect();
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<&str> = vec![".."; a.len() - same];
    parts.extend(&b[same..]);
    parts.join(&SEP.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn as_node_path() {
        assert_eq!(normalize("/a/b/../c/./d/"), "/a/c/d/");
        assert_eq!(normalize("a//b/../../.."), "..");
        assert_eq!(normalize("/.."), "/");
        assert_eq!(join_tidy("/a/b", "../c"), "/a/c");
        assert_eq!(relative("/a/b", "/a/b"), "");
        assert_eq!(relative("/a/b", "/a/b/c/d"), "c/d");
        assert_eq!(relative("/a/b/x", "/a/c"), "../../c");
        assert_eq!(resolve("/a/b/"), "/a/b");
    }
}
