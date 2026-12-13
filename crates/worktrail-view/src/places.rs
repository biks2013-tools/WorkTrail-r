//! Port of the parts of app/Sources/WorktreeKit/AppConfig.swift and of AppModel.swift that judge a folder or the
//! app's own arguments without touching anything: whether a cloud service syncs a folder, and which launch flags
//! are passed on to every command. (Reading and writing the settings is the core's `config …` commands.)

/// The cloud service that syncs `path`, by where it is: the tree holds copies of work correspondence, so such a
/// folder needs the user's yes before it becomes the tree's folder or a project collection.
pub fn sync_service(path: &str, home: &str) -> Option<String> {
    let folder = if path.ends_with('/') { path.to_string() } else { format!("{path}/") };
    if folder.starts_with(&format!("{home}/Library/Mobile Documents/")) {
        return Some("iCloud Drive".to_string());
    }
    const NAMES: [&str; 7] = ["OneDrive", "Dropbox", "Google Drive", "GoogleDrive", "SharePoint", "Box", "iCloud Drive"];
    let cloud = format!("{home}/Library/CloudStorage/");
    if let Some(relative) = folder.strip_prefix(&cloud) {
        let provider = relative.split('/').find(|part| !part.is_empty()).unwrap_or("");
        return Some(NAMES.iter().find(|name| provider.starts_with(**name)).map_or_else(|| provider.to_string(), |name| name.to_string()));
    }
    for part in folder.split('/').filter(|part| !part.is_empty()) {
        if let Some(name) = NAMES.iter().find(|name| part == **name || part.starts_with(&format!("{name} ")) || part.starts_with(&format!("{name}-"))) {
            return Some(name.to_string());
        }
    }
    None
}

/// `--root`, `--meetings-dir` and `--mail-command` given to the app are passed on to every command, where flags
/// override every other source. This is how the app is pointed at another tree.
pub fn launch_arguments(arguments: &[String]) -> Vec<String> {
    const PASSED: [&str; 3] = ["--root", "--meetings-dir", "--mail-command"];
    let mut out = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        if PASSED.contains(&arguments[index].as_str()) && index + 1 < arguments.len() {
            out.push(arguments[index].clone());
            out.push(arguments[index + 1].clone());
            index += 2;
        } else {
            index += 1;
        }
    }
    out
}

/// The launch flags without `--root` and its value: the user chose another folder in a window, so the one the app
/// was started with no longer holds.
pub fn without_root(arguments: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        if arguments[index] == "--root" {
            index += 2;
        } else {
            kept.push(arguments[index].clone());
            index += 1;
        }
    }
    kept
}

/// Whether a link read in an email or a document may be given to the system to open: an address of the web or of
/// mail, nothing else. Upstream opened any address (`AppModel.openLink`), and a Safe Links wrapper can carry any
/// text as its target (`EmailLinks.unwrap`), a script or a file among them; what is read is not trusted.
pub fn openable_link(text: &str) -> bool {
    let lower = text.trim_start().to_ascii_lowercase();
    ["https://", "http://", "mailto:"].iter().any(|scheme| lower.starts_with(scheme) && lower.len() > scheme.len())
}
