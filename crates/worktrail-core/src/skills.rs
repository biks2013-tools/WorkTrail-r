//! Port of src/skills.ts: the assistant's skills, folders of instructions (a SKILL.md and the files it refers
//! to) in the tool's own folder, `<tool folder>/skills/<name>`, usually links to skills installed elsewhere. The
//! assistant reads them (`skill show`) and follows them with the tools it has; nothing in a skill is ever run.

use crate::errors::{Error, Result};
use crate::paths::{SEP, basename, exists, is_absolute, join, join_tidy, normalize, relative};
use crate::settings::private_dir;
use crate::text::{compare, js_re, js_sort, js_trim};
use serde_json::{Value, json};

pub const SKILL_FILE: &str = "SKILL.md";
/// A skill's file is read whole up to this size.
const LARGEST: u64 = 2 * 1024 * 1024;

pub fn skills_dir(tool_dir: &str) -> String {
    join(tool_dir, "skills")
}

fn real(path: &str) -> Result<String> {
    Ok(std::fs::canonicalize(path)?.to_string_lossy().into_owned())
}

struct FrontMatter {
    name: Option<String>,
    description: Option<String>,
    body: String,
}

/// `name` and `description` of a SKILL.md's front matter (YAML, the plain one-line or folded values skills use).
fn front_matter(text: &str) -> FrontMatter {
    let Some(m) = js_re!(r"^---\r?\n((?s:.)*?)\r?\n---\r?\n?").captures(text) else {
        return FrontMatter { name: None, description: None, body: text.to_string() };
    };
    let head = m.get(1).map_or("", |g| g.as_str());
    let value = |key: &str| -> Option<String> {
        // A line of JavaScript's pattern ends at any of its four line ends, and so does "." stop there.
        let pattern = regex::Regex::new(&format!(r"(?m)(?:^|[\r\u{{2028}}\u{{2029}}]){key}:[ \t]*([^\n\r\u{{2028}}\u{{2029}}]*(?:\r?\n[ \t]+[^\n\r\u{{2028}}\u{{2029}}]*)*)")).ok()?;
        let found = pattern.captures(head)?.get(1)?.as_str().to_string();
        let found = js_re!(r"^[>|][+-]?[ \t]*\r?\n").replace(&found, "").into_owned();
        let whole = found.split('\n').map(|l| js_trim(l.strip_suffix('\r').unwrap_or(l))).collect::<Vec<_>>().join(" ");
        let joined = js_trim(&whole);
        // Quotes around the whole value go.
        let first = joined.chars().next()?;
        let bare = if (first == '"' || first == '\'') && joined.len() >= 2 && joined.ends_with(first) { &joined[1..joined.len() - 1] } else { joined };
        (!bare.is_empty()).then(|| bare.to_string())
    };
    FrontMatter { name: value("name"), description: value("description"), body: text[m.get(0).map_or(0, |g| g.end())..].to_string() }
}

struct Skill {
    name: String,
    /// Where the skill really is.
    folder: String,
    linked: bool,
}

fn skills(tool_dir: &str) -> Result<Vec<Skill>> {
    let dir = skills_dir(tool_dir);
    if !exists(&dir) {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = join(&dir, &name);
        let linked = std::fs::symlink_metadata(&path)?.file_type().is_symlink();
        // A link whose skill is gone, or a folder without a SKILL.md, is not a skill.
        if !exists(&join(&path, SKILL_FILE)) {
            continue;
        }
        out.push(Skill { name, folder: real(&path)?, linked });
    }
    out.sort_by(|a, b| compare(&a.name, &b.name));
    Ok(out)
}

fn files(folder: &str) -> Result<Vec<String>> {
    fn walk(folder: &str, under: &str, out: &mut Vec<String>) -> Result<()> {
        for entry in std::fs::read_dir(if under.is_empty() { folder.to_string() } else { join(folder, under) })? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = if under.is_empty() { name } else { format!("{under}/{name}") };
            // As the folder lists it: a link is neither a folder nor a file here.
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(folder, &path, out)?;
            } else if kind.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out)?;
    js_sort(&mut out);
    Ok(out)
}

fn read_text(path: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&std::fs::read(path)?).into_owned())
}

pub fn list_skills(tool_dir: &str) -> Result<Vec<Value>> {
    skills(tool_dir)?
        .into_iter()
        .map(|s| {
            let meta = front_matter(&read_text(&join(&s.folder, SKILL_FILE))?);
            Ok(json!({ "name": s.name, "title": meta.name.unwrap_or_else(|| s.name.clone()), "description": meta.description, "folder": s.folder, "linked": s.linked, "files": files(&s.folder)?.len() }))
        })
        .collect()
}

fn find_skill(tool_dir: &str, name: &str) -> Result<Skill> {
    let mut all = skills(tool_dir)?;
    match all.iter().position(|s| s.name.to_lowercase() == js_trim(name).to_lowercase()) {
        Some(at) => Ok(all.swap_remove(at)),
        None => {
            let rest = if all.is_empty() {
                format!(" None is installed: {} skill add <folder>", crate::brand::EXECUTABLE)
            } else {
                format!(" There {}: {}.", if all.len() == 1 { "is" } else { "are" }, all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", "))
            };
            Err(Error::not_found(format!("No skill \"{name}\".{rest}")))
        }
    }
}

/// A skill's instructions (its SKILL.md) with the names of its other files, or one of those files.
pub fn show_skill(tool_dir: &str, name: &str, file: Option<&str>) -> Result<Value> {
    let skill = find_skill(tool_dir, name)?;
    let Some(file) = file else {
        let meta = front_matter(&read_text(&join(&skill.folder, SKILL_FILE))?);
        let others: Vec<String> = files(&skill.folder)?.into_iter().filter(|f| f != SKILL_FILE).collect();
        return Ok(json!({ "name": skill.name, "description": meta.description, "file": SKILL_FILE, "text": meta.body, "files": others }));
    };
    let path = if is_absolute(file) { normalize(file) } else { join_tidy(&skill.folder, file) };
    let path = if path.len() > 1 { path.trim_end_matches(SEP).to_string() } else { path };
    let inside = relative(&skill.folder, &path);
    if inside.is_empty() || inside.starts_with("..") || is_absolute(&inside) {
        return Err(Error::usage(format!("\"{file}\" is not a file of the skill \"{}\".", skill.name)));
    }
    // A link inside the skill must not lead out of it.
    let is_file = std::fs::metadata(&path).is_ok_and(|m| m.is_file());
    if !is_file || !real(&path)?.starts_with(&format!("{}{SEP}", skill.folder)) {
        return Err(Error::not_found(format!("The skill \"{}\" has no file \"{file}\". Its files: {} skill show {}", skill.name, crate::brand::EXECUTABLE, skill.name)));
    }
    if std::fs::metadata(&path)?.len() > LARGEST {
        return Err(Error::usage(format!("\"{file}\" is larger than 2 MB.")));
    }
    let data = std::fs::read(&path)?;
    if data.iter().take(8000).any(|byte| *byte == 0) {
        return Err(Error::usage(format!("\"{file}\" of the skill \"{}\" is not a text file.", skill.name)));
    }
    Ok(json!({ "name": skill.name, "file": inside.split(SEP).collect::<Vec<_>>().join("/"), "text": String::from_utf8_lossy(&data) }))
}

fn link_dir(to: &str, link: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(to, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(to, link)
    }
}

/// Makes a skill of the folder (an absolute path), by a link to it in the tool's skills folder.
pub fn add_skill(tool_dir: &str, source: &str, name: Option<&str>) -> Result<Value> {
    if !std::fs::metadata(source).is_ok_and(|m| m.is_dir()) {
        return Err(Error::not_found(format!("There is no folder {source}.")));
    }
    if !exists(&join(source, SKILL_FILE)) {
        return Err(Error::usage(format!("{source} is not a skill: it has no {SKILL_FILE}.")));
    }
    let called = js_trim(name.unwrap_or_else(|| basename(source))).to_string();
    if !js_re!(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").is_match(&called) {
        return Err(Error::usage(format!("\"{called}\" cannot be a skill's name: letters, digits, \".\", \"_\" and \"-\", at most 64. Give one with --name.")));
    }
    let dir = skills_dir(tool_dir);
    private_dir(&dir)?;
    let link = join(&dir, &called);
    if std::fs::symlink_metadata(&link).is_ok() {
        return Err(Error::conflict(format!("There is a skill \"{called}\" already ({link}). Remove it first, or give another name with --name.")));
    }
    let folder = real(source)?;
    link_dir(&folder, &link)?;
    Ok(json!({ "added": called, "folder": folder, "link": link }))
}

/// Takes a skill away: its link is removed, the skill's folder is not touched.
pub fn remove_skill(tool_dir: &str, name: &str) -> Result<Value> {
    let link = join(&skills_dir(tool_dir), js_trim(name));
    let Ok(meta) = std::fs::symlink_metadata(&link) else {
        return Err(Error::not_found(format!("No skill \"{name}\".")));
    };
    if !meta.file_type().is_symlink() {
        return Err(Error::usage(format!("The skill \"{name}\" is a folder of its own, not a link ({link}): the tool does not erase it. Move it away in Finder.")));
    }
    let folder = if exists(&link) { Some(real(&link)?) } else { None };
    // A link to a folder is taken away as the file it is; the folder it leads to stays.
    std::fs::remove_file(&link).or_else(|_| std::fs::remove_dir(&link))?;
    Ok(json!({ "removed": js_trim(name), "folder": folder, "kept": true }))
}
