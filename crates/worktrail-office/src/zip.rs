//! Port of src/lib/zip.ts — the small part of the ZIP format that Office files and `file zip / unzip` need:
//! stored and deflated entries, no encryption, no ZIP64.
//!
//! A time is given as ZIP keeps it: the wall clock of whoever wrote the archive, with no zone. Turning it into a
//! moment is the caller's.

const EOCD: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

/// A time as ZIP keeps it. The fields are as they are written and may be out of range (month 0, second 60).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DosTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
}

/// An entry of an archive as its directory lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct ZipEntry {
    pub name: String,
    /// Bytes when unpacked.
    pub size: u64,
    pub compressed_size: u64,
    pub modified: Option<DosTime>,
    pub directory: bool,
}

struct Entry {
    name: String,
    method: u16,
    compressed_size: usize,
    size: usize,
    local_offset: usize,
    modified: Option<DosTime>,
}

pub struct ZipArchive {
    buf: Vec<u8>,
    entries: Vec<Entry>,
}

fn dos_time(date: u16, time: u16) -> Option<DosTime> {
    if date == 0 {
        return None;
    }
    let (date, time) = (i32::from(date), i32::from(time));
    Some(DosTime { year: (date >> 9) + 1980, month: (date >> 5) & 0xf, day: date & 0x1f, hour: time >> 11, minute: (time >> 5) & 0x3f, second: (time & 0x1f) * 2 })
}

fn u16_at(buf: &[u8], at: usize) -> Result<u16, String> {
    buf.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(|| "the file ends before its directory does".to_string())
}

fn u32_at(buf: &[u8], at: usize) -> Result<u32, String> {
    buf.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| "the file ends before its directory does".to_string())
}

impl ZipArchive {
    pub fn new(buf: Vec<u8>) -> Result<ZipArchive, String> {
        let mut eocd = None;
        if buf.len() >= 22 {
            let last = buf.len() - 22;
            let first = last.saturating_sub(0xffff);
            for i in (first..=last).rev() {
                if u32_at(&buf, i)? == EOCD {
                    eocd = Some(i);
                    break;
                }
            }
        }
        let Some(eocd) = eocd else {
            return Err("not a ZIP file (no end-of-central-directory record)".to_string());
        };
        let count = u16_at(&buf, eocd + 10)?;
        let start = u32_at(&buf, eocd + 16)?;
        if count == 0xffff || start == 0xffff_ffff {
            return Err("ZIP64 archives are not supported".to_string());
        }
        let mut p = start as usize;
        let mut entries: Vec<Entry> = Vec::new();
        for _ in 0..count {
            if u32_at(&buf, p)? != CENTRAL {
                return Err("corrupt ZIP central directory".to_string());
            }
            if u16_at(&buf, p + 8)? & 0x1 != 0 {
                return Err("encrypted ZIP entries are not supported (is the document password-protected?)".to_string());
            }
            let name_len = u16_at(&buf, p + 28)? as usize;
            let extra_len = u16_at(&buf, p + 30)? as usize;
            let comment_len = u16_at(&buf, p + 32)? as usize;
            let name = String::from_utf8_lossy(buf.get(p + 46..p + 46 + name_len).ok_or("the file ends before its directory does")?).into_owned();
            let entry = Entry {
                method: u16_at(&buf, p + 10)?,
                compressed_size: u32_at(&buf, p + 20)? as usize,
                size: u32_at(&buf, p + 24)? as usize,
                local_offset: u32_at(&buf, p + 42)? as usize,
                modified: dos_time(u16_at(&buf, p + 14)?, u16_at(&buf, p + 12)?),
                name,
            };
            // A name listed twice keeps its first place and its last entry.
            match entries.iter().position(|e| e.name == entry.name) {
                Some(at) => entries[at] = entry,
                None => entries.push(entry),
            }
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(ZipArchive { buf, entries })
    }

    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }

    /// Every entry, in the order of the archive's directory.
    pub fn list(&self) -> Vec<ZipEntry> {
        self.entries
            .iter()
            .map(|e| ZipEntry { name: e.name.clone(), size: e.size as u64, compressed_size: e.compressed_size as u64, modified: e.modified, directory: e.name.ends_with('/') })
            .collect()
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.iter().any(|e| e.name == name)
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let Some(e) = self.entries.iter().find(|e| e.name == name) else {
            return Err(format!("the archive has no entry \"{name}\""));
        };
        let p = e.local_offset;
        let corrupt = || format!("corrupt ZIP local header for \"{name}\"");
        if u32_at(&self.buf, p).map_err(|_| corrupt())? != LOCAL {
            return Err(corrupt());
        }
        let start = p + 30 + u16_at(&self.buf, p + 26).map_err(|_| corrupt())? as usize + u16_at(&self.buf, p + 28).map_err(|_| corrupt())? as usize;
        let data = &self.buf[start.min(self.buf.len())..(start + e.compressed_size).min(self.buf.len())];
        match e.method {
            0 => Ok(data.to_vec()),
            // Never more than the directory says: an entry that unpacks to more is refused, not followed.
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(data, e.size.max(1)).map_err(|error| match error.status {
                miniz_oxide::inflate::TINFLStatus::HasMoreOutput => "it unpacks to more than the archive says".to_string(),
                _ => "its compressed data is damaged".to_string(),
            }),
            other => Err(format!("unsupported ZIP compression method {other} for \"{name}\"")),
        }
    }

    pub fn text(&self, name: &str) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.read(name)?).into_owned())
    }
}

/// The CRC-32 of ZIP (and of `node:zlib`'s `crc32`).
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (n, slot) in table.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        table
    });
    !data.iter().fold(!0u32, |crc, byte| table[((crc ^ u32::from(*byte)) & 0xff) as usize] ^ (crc >> 8))
}

pub struct ZipFile<'a> {
    pub name: &'a str,
    pub data: &'a [u8],
    /// The wall-clock time to write; none, or a year before 1980, is written as 1980-01-01.
    pub modified: Option<DosTime>,
}

fn dos_parts(time: Option<DosTime>) -> (u16, u16) {
    match time {
        Some(t) if t.year >= 1980 => ((((t.year - 1980) << 9) | (t.month << 5) | t.day) as u16, ((t.hour << 11) | (t.minute << 5) | (t.second / 2)) as u16),
        _ => (0x21, 0),
    }
}

/// An archive of the files given, each deflated unless that does not make it smaller. The compressed bytes are
/// this program's (miniz_oxide), not upstream's (zlib): they unpack to the same files, but the archive is not
/// the same bytes, nor always the same size.
pub fn write_zip(files: &[ZipFile]) -> Vec<u8> {
    let mut locals: Vec<u8> = Vec::new();
    let mut centrals: Vec<u8> = Vec::new();
    for file in files {
        let offset = locals.len() as u32;
        let name = file.name.as_bytes();
        let deflated = miniz_oxide::deflate::compress_to_vec(file.data, 6);
        let stored = deflated.len() >= file.data.len();
        let data: &[u8] = if stored { file.data } else { &deflated };
        let crc = crc32(file.data);
        let (date, time) = dos_parts(file.modified);
        let method: u16 = if stored { 0 } else { 8 };
        locals.extend(LOCAL.to_le_bytes());
        locals.extend(20u16.to_le_bytes()); // version needed
        locals.extend(0x0800u16.to_le_bytes()); // UTF-8 names
        locals.extend(method.to_le_bytes());
        locals.extend(time.to_le_bytes());
        locals.extend(date.to_le_bytes());
        locals.extend(crc.to_le_bytes());
        locals.extend((data.len() as u32).to_le_bytes());
        locals.extend((file.data.len() as u32).to_le_bytes());
        locals.extend((name.len() as u16).to_le_bytes());
        locals.extend(0u16.to_le_bytes());
        locals.extend(name);
        locals.extend(data);
        centrals.extend(CENTRAL.to_le_bytes());
        centrals.extend(20u16.to_le_bytes());
        centrals.extend(20u16.to_le_bytes());
        centrals.extend(0x0800u16.to_le_bytes());
        centrals.extend(method.to_le_bytes());
        centrals.extend(time.to_le_bytes());
        centrals.extend(date.to_le_bytes());
        centrals.extend(crc.to_le_bytes());
        centrals.extend((data.len() as u32).to_le_bytes());
        centrals.extend((file.data.len() as u32).to_le_bytes());
        centrals.extend((name.len() as u16).to_le_bytes());
        centrals.extend([0u8; 12]); // extra, comment, disk, attributes
        centrals.extend(offset.to_le_bytes());
        centrals.extend(name);
    }
    let mut out = locals;
    let offset = out.len() as u32;
    let central_size = centrals.len() as u32;
    out.extend(centrals);
    out.extend(EOCD.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend(central_size.to_le_bytes());
    out.extend(offset.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let long = "the same words again and again ".repeat(200);
        let when = DosTime { year: 2026, month: 12, day: 12, hour: 13, minute: 45, second: 58 };
        let zip = write_zip(&[
            ZipFile { name: "a.txt", data: b"abc", modified: Some(when) },
            ZipFile { name: "φάκελος/long.txt", data: long.as_bytes(), modified: None },
        ]);
        let archive = ZipArchive::new(zip).unwrap();
        assert_eq!(archive.names(), ["a.txt", "φάκελος/long.txt"]);
        assert_eq!(archive.read("a.txt").unwrap(), b"abc");
        assert_eq!(archive.text("φάκελος/long.txt").unwrap(), long);
        let listed = archive.list();
        assert_eq!((listed[0].size, listed[0].compressed_size, listed[0].modified), (3, 3, Some(when)));
        assert!(listed[1].compressed_size < listed[1].size);
        assert_eq!(listed[1].modified, Some(DosTime { year: 1980, month: 1, day: 1, hour: 0, minute: 0, second: 0 }));
        assert!(archive.read("missing").is_err());
    }

    #[test]
    fn the_checksum_is_the_zip_one() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn what_is_not_an_archive_is_refused() {
        assert_eq!(ZipArchive::new(b"short".to_vec()).err().unwrap(), "not a ZIP file (no end-of-central-directory record)");
        assert_eq!(ZipArchive::new(vec![0; 100]).err().unwrap(), "not a ZIP file (no end-of-central-directory record)");
    }

    #[test]
    fn an_entry_that_unpacks_to_more_than_it_says_is_refused() {
        let long = vec![b'a'; 10_000];
        let mut zip = write_zip(&[ZipFile { name: "a", data: &long, modified: None }]);
        // The size the directory gives, made smaller than the truth.
        let central = zip.windows(4).rposition(|w| w == CENTRAL.to_le_bytes()).unwrap();
        zip[central + 24..central + 28].copy_from_slice(&100u32.to_le_bytes());
        assert_eq!(ZipArchive::new(zip).unwrap().read("a").err().unwrap(), "it unpacks to more than the archive says");
    }
}
