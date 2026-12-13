//! Port of src/archives.ts — ZIP files of a node: what one holds (`file unzip --list`), unpacking it into a
//! folder of the node (`file unzip`) and packing files and folders of the node into one (`file zip`). Both only
//! add files: nothing that is there is replaced, and everything is checked before anything is written.

use crate::brand::EXECUTABLE;
use crate::emails::{read_emails, same_path};
use crate::errors::{Error, Result};
use crate::files::{check_name, clean_path, list_files};
use crate::paths::{SEP, basename, dirname, exists, extname, is_absolute, is_dir, join, join_tidy, relative};
use crate::ports::iso;
use crate::store::{NODE_FILE, TreeNode};
use crate::text::nfc;
use jiff::tz::TimeZone;
use serde_json::Value;
use worktrail_contract::{ArchiveEntry, ArchiveListing, FileRow, SkippedEntry, Unzipped, Zipped};
use worktrail_office::zip::{DosTime, ZipArchive, ZipEntry, ZipFile, write_zip};

/// No more than this is unpacked from one archive, one entry, or in entries.
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
const MAX_ENTRY: u64 = 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;
const GB: u64 = 1024 * 1024 * 1024;

/// What macOS puts into archives beside the files: left out. Upstream's `/(^|\/)(__MACOSX\/|\.DS_Store$|\._)/`.
fn noise(name: &str) -> bool {
    let starts = std::iter::once(0).chain(name.match_indices('/').map(|(at, _)| at + 1));
    starts.into_iter().any(|at| {
        let rest = &name[at..];
        rest.starts_with("__MACOSX/") || rest == ".DS_Store" || rest.starts_with("._")
    })
}

struct Source {
    file: String,
    label: String,
    in_folder: Option<FileRow>,
}

/// A file of the node (path from its folder, or absolute) or a saved attachment of one of its emails.
fn source_file(node: &TreeNode, given: &str) -> Result<Source> {
    let absolute = if is_absolute(given) { given.to_string() } else { join_tidy(&node.dir, given) };
    let path = clean_path(&if is_absolute(given) { relative(&node.dir, given).split(SEP).collect::<Vec<_>>().join("/") } else { given.to_string() });
    if let Some(row) = list_files(node)?.into_iter().find(|f| nfc(&f.path) == path || f.file == absolute) {
        return Ok(Source { file: row.file.clone(), label: row.path.clone(), in_folder: Some(row) });
    }
    for entry in read_emails(node)? {
        let attachments = entry.email.get("attachments").and_then(Value::as_array);
        let found = attachments.and_then(|all| {
            all.iter().find(|a| a.get("file").and_then(Value::as_str).is_some_and(|file| !file.is_empty() && same_path(&join_tidy(&entry.dir, file), &absolute)))
        });
        if let Some(attachment) = found {
            let name = attachment.get("name").and_then(Value::as_str).unwrap_or("undefined").to_string();
            if !exists(&absolute) {
                return Err(Error::not_found(format!("The file of the attachment \"{name}\" is not on disk.")));
            }
            return Ok(Source { file: absolute, label: name, in_folder: None });
        }
    }
    Err(Error::not_found(format!("\"{}\" has no file or saved attachment \"{path}\".", node.path)))
}

fn open_zip(file: &str) -> Result<ZipArchive> {
    if std::fs::metadata(file)?.len() > MAX_TOTAL {
        return Err(Error::usage(format!("\"{}\" is larger than {} GB.", basename(file), MAX_TOTAL / GB)));
    }
    ZipArchive::new(std::fs::read(file)?).map_err(|why| Error::usage(format!("\"{}\" cannot be read as a ZIP file: {why}.", basename(file))))
}

struct Place {
    dir: String,
    path: String,
    made: bool,
}

/// A real folder of the node by its path ("" or "/": the node's own folder); with `make`, one that is not there
/// is allowed (it is made when the files are written).
fn folder_of(node: &TreeNode, given: &str, make: bool) -> Result<Place> {
    let parts = clean_path(given).split('/').filter(|p| !p.is_empty()).map(check_name).collect::<Result<Vec<_>>>()?;
    let mut dir = node.dir.clone();
    let mut made = false;
    for (index, part) in parts.iter().enumerate() {
        dir = join(&dir, part);
        let shown = parts[..=index].join("/");
        if !exists(&dir) {
            if !make {
                return Err(Error::not_found(format!("\"{}\" has no folder \"{shown}\". Make it with: {EXECUTABLE} file mkdir", node.path)));
            }
            made = true;
            continue;
        }
        if !is_dir(&dir) {
            return Err(Error::conflict(format!("\"{shown}\" is a file.")));
        }
        if exists(&join(&dir, NODE_FILE)) {
            return Err(Error::conflict(format!("\"{shown}\" is a node of its own.")));
        }
    }
    Ok(Place { dir, path: parts.join("/"), made })
}

/// The moment a time of an archive names on the user's clock, as JavaScript's `new Date(y, m, d, h, mi, s)`
/// takes it: fields out of their range carry over.
fn moment(time: DosTime, zone: &TimeZone) -> Option<jiff::Timestamp> {
    let start = jiff::civil::date(i16::try_from(time.year).ok()?, 1, 1).at(0, 0, 0, 0);
    let at = start
        .checked_add(jiff::Span::new().months(time.month - 1))
        .ok()?
        .checked_add(jiff::Span::new().days(time.day - 1).hours(time.hour).minutes(time.minute).seconds(time.second))
        .ok()?;
    Some(zone.to_zoned_datetime(at).ok()?.timestamp())
}

fn dos_time(at: jiff::Timestamp, zone: &TimeZone) -> DosTime {
    let local = at.to_zoned_datetime(zone.clone());
    DosTime { year: local.year().into(), month: local.month().into(), day: local.day().into(), hour: local.hour().into(), minute: local.minute().into(), second: local.second().into() }
}

/// What a ZIP file of the node (or a saved attachment) holds, without unpacking it.
pub fn list_archive(node: &TreeNode, given: &str, zone: &TimeZone) -> Result<ArchiveListing> {
    let source = source_file(node, given)?;
    let entries: Vec<ZipEntry> = open_zip(&source.file)?.list().into_iter().filter(|e| !noise(&e.name)).collect();
    Ok(ArchiveListing {
        node: node.path.clone(),
        file: source.label,
        files: entries.iter().filter(|e| !e.directory).count(),
        size: entries.iter().map(|e| e.size).sum(),
        entries: entries.into_iter().map(|e| ArchiveEntry { size: e.size, modified: e.modified.and_then(|t| moment(t, zone)).map(iso), folder: e.directory, name: e.name }).collect(),
    })
}

/// Unpacks a ZIP file of the node (or a saved attachment) into a folder of the node: `to`, made when it is not
/// there, else a new folder named after the archive beside it (in the node's own folder for an attachment). The
/// archive's folders are kept. An entry whose name has a path out of the folder, or a name the tree keeps for
/// itself, is left out and reported; macOS's extra files (__MACOSX, .DS_Store) are left out silently. A file
/// that is already there is never replaced: then nothing is unpacked.
pub fn unzip_file(node: &TreeNode, given: &str, to: Option<&str>, zone: &TimeZone) -> Result<Unzipped> {
    let source = source_file(node, given)?;
    let zip = open_zip(&source.file)?;
    let name = basename(&source.file);
    let stem = &name[..name.len() - extname(name).len()];
    let target = match to {
        Some(to) => folder_of(node, to, true)?,
        None => {
            let near = source.in_folder.as_ref().map(|row| row.path.rsplit_once('/').map(|(above, _)| above).unwrap_or("")).unwrap_or("");
            let path = if near.is_empty() { stem.to_string() } else { format!("{near}/{stem}") };
            let place = folder_of(node, &path, true)?;
            if !place.made {
                return Err(Error::conflict(format!("There is already a \"{path}\". Name the folder to unpack into with --to.")));
            }
            place
        }
    };
    let mut skipped = Vec::new();
    let mut plan: Vec<(ZipEntry, String)> = Vec::new();
    let mut total = 0;
    for entry in zip.list() {
        if noise(&entry.name) {
            continue;
        }
        let raw = entry.name.replace('\\', "/");
        let parts: Vec<&str> = raw.split('/').filter(|p| !p.is_empty()).collect();
        if raw.starts_with('/') || parts.contains(&"..") {
            skipped.push(SkippedEntry { name: entry.name, why: "its path leads out of the folder".to_string() });
            continue;
        }
        if let Some(error) = parts.iter().find_map(|part| check_name(part).err()) {
            skipped.push(SkippedEntry { name: entry.name, why: error.message });
            continue;
        }
        if entry.directory || parts.is_empty() {
            continue;
        }
        if entry.size > MAX_ENTRY {
            return Err(Error::usage(format!("\"{}\" unpacks to more than {} GB.", entry.name, MAX_ENTRY / GB)));
        }
        total += entry.size;
        let path = parts.join("/");
        plan.push((entry, path));
    }
    if plan.len() > MAX_ENTRIES {
        return Err(Error::usage(format!("\"{}\" holds more than {MAX_ENTRIES} files.", source.label)));
    }
    if total > MAX_TOTAL {
        return Err(Error::usage(format!("\"{}\" unpacks to more than {} GB.", source.label, MAX_TOTAL / GB)));
    }
    let shown = |path: &str| if target.path.is_empty() { path.to_string() } else { format!("{}/{path}", target.path) };
    let mut lower: Vec<String> = plan.iter().map(|p| nfc(&p.1).to_lowercase()).collect();
    lower.sort();
    if lower.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(Error::conflict(format!("\"{}\" holds two files of the same name.", source.label)));
    }
    let sep = SEP.to_string();
    for (_, path) in &plan {
        let file = join(&target.dir, &path.replace('/', &sep));
        if exists(&file) {
            return Err(Error::conflict(format!("There is already a \"{}\"; nothing was unpacked.", shown(path))));
        }
        // A file of the archive where another of its entries needs a folder, or a file of the node on the way.
        let mut up = dirname(&file);
        while up.len() > target.dir.len() {
            if exists(&up) && !is_dir(&up) {
                return Err(Error::conflict(format!("\"{}\" is a file; nothing was unpacked.", relative(&node.dir, &up))));
            }
            if exists(&join(&up, NODE_FILE)) {
                return Err(Error::conflict(format!("\"{}\" is a node of its own; nothing was unpacked.", relative(&node.dir, &up))));
            }
            up = dirname(&up);
        }
    }
    // Every entry is read before anything is written, so a damaged archive leaves nothing behind.
    let mut data = Vec::new();
    for (entry, _) in &plan {
        data.push(zip.read(&entry.name).map_err(|why| Error::usage(format!("\"{}\" of \"{}\" cannot be unpacked: {why}.", entry.name, source.label)))?);
    }
    std::fs::create_dir_all(&target.dir)?;
    for ((entry, path), bytes) in plan.iter().zip(&data) {
        let file = join(&target.dir, &path.replace('/', &sep));
        std::fs::create_dir_all(dirname(&file))?;
        let mut written = std::fs::OpenOptions::new().write(true).create_new(true).open(&file)?;
        std::io::Write::write_all(&mut written, bytes)?;
        if let Some(at) = entry.modified.and_then(|t| moment(t, zone)) {
            let ms = at.as_millisecond();
            let span = std::time::Duration::from_millis(ms.unsigned_abs());
            let time = if ms >= 0 { std::time::UNIX_EPOCH + span } else { std::time::UNIX_EPOCH - span };
            written.set_times(std::fs::FileTimes::new().set_accessed(time).set_modified(time))?;
        }
    }
    Ok(Unzipped { node: node.path.clone(), file: source.label, to: target.path.clone(), files: plan.iter().map(|p| shown(&p.1)).collect(), skipped })
}

/// Packs files and folders of the node (and saved attachments) into a new ZIP file of the node (`to`: its path
/// from the node's folder, in a folder that is there; ".zip" is added when missing). A folder goes in with what
/// it holds, under its name; files keep their times. Refused when the file is there.
pub fn zip_files(node: &TreeNode, paths: &[String], to: &str, zone: &TimeZone) -> Result<Zipped> {
    let wanted = clean_path(to);
    if wanted.is_empty() {
        return Err(Error::usage("--to needs the name of the ZIP file."));
    }
    let (above, last) = wanted.rsplit_once('/').unwrap_or(("", &wanted));
    let name = check_name(&if last.to_lowercase().ends_with(".zip") { last.to_string() } else { format!("{last}.zip") })?;
    let folder = folder_of(node, above, false)?;
    let out = join(&folder.dir, &name);
    let path = if folder.path.is_empty() { name.clone() } else { format!("{}/{name}", folder.path) };
    if exists(&out) {
        return Err(Error::conflict(format!("There is already a \"{path}\".")));
    }
    let rows = list_files(node)?;
    // (name in the archive, file, the time it carries)
    let mut entries: Vec<(String, String, jiff::Timestamp)> = Vec::new();
    let mut given: Vec<&String> = Vec::new();
    for path in paths {
        if !given.contains(&path) {
            given.push(path);
        }
    }
    for one in given {
        let source = source_file(node, one)?;
        match &source.in_folder {
            Some(top) if top.kind == "folder" => {
                let prefix = format!("{}/", top.path);
                for row in rows.iter().filter(|r| r.kind == "file" && r.path.starts_with(&prefix)) {
                    let at = row.modified.parse().map_err(|_| Error::internal(format!("the time of {} cannot be read", row.file)))?;
                    entries.push((format!("{}/{}", top.name, &row.path[prefix.len()..]), row.file.clone(), at));
                }
            }
            _ => {
                let at = jiff::Timestamp::try_from(std::fs::metadata(&source.file)?.modified()?).map_err(|e| Error::internal(e.to_string()))?;
                entries.push((basename(&source.file).to_string(), source.file.clone(), at));
            }
        }
    }
    if entries.is_empty() {
        return Err(Error::usage("There is nothing to pack: the folders are empty."));
    }
    let mut lower: Vec<String> = entries.iter().map(|e| nfc(&e.0).to_lowercase()).collect();
    lower.sort();
    if lower.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(Error::conflict("Two of these have the same name and cannot be in one ZIP file."));
    }
    let mut total = 0;
    for entry in &entries {
        total += std::fs::metadata(&entry.1)?.len();
    }
    if total > MAX_TOTAL / 2 {
        return Err(Error::usage(format!("These are more than {} GB.", MAX_TOTAL / 2 / GB)));
    }
    let names: Vec<String> = entries.iter().map(|e| nfc(&e.0)).collect();
    let mut data = Vec::new();
    for entry in &entries {
        data.push(std::fs::read(&entry.1)?);
    }
    let files: Vec<ZipFile> = entries.iter().enumerate().map(|(i, e)| ZipFile { name: &names[i], data: &data[i], modified: Some(dos_time(e.2, zone)) }).collect();
    let zip = write_zip(&files);
    let mut written = std::fs::OpenOptions::new().write(true).create_new(true).open(&out)?;
    std::io::Write::write_all(&mut written, &zip)?;
    Ok(Zipped { node: node.path.clone(), file: path, size: zip.len() as u64, entries: entries.into_iter().map(|e| e.0).collect() })
}
