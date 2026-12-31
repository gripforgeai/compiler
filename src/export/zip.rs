//! The archive itself, in ONE form: [`write`] gives the same bytes for the same files (sorted by path, one date, one
//! compressor, a line of the directory for each file and nothing else), and [`read`] takes that form only. A zip says a
//! file twice, before its content and in the directory at the end, and has room for more (extra fields, comments, bytes
//! nobody names): programs disagree on what they believe. Here every header read is compared, byte for byte, with the one
//! [`write`] would have written, so that no other program can see in an accepted archive another file than this one did.
//! No ZIP64: an archive stays under 4 GiB and 65 535 files.

use super::Files;
use flate2::{bufread::DeflateDecoder, write::DeflateEncoder, Compression, Crc};
use std::collections::HashSet;
use std::io::{BufRead, Error, Read, Result, Write};

const LOCAL: &[u8] = b"PK\x03\x04";
const CENTRAL: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
/// Before each content: the signature, then the fields of [`Entry::common`].
const HEAD: usize = 30;
/// The version that reads it (2.0), the name in UTF-8, 1980-01-01 00:00 (the first date a zip can say).
const VERSION: u16 = 20;
const UTF8: u16 = 1 << 11;
const DATE: u16 = 0x0021;

/// The bounds of an archive, the same to write one and to read it.
#[derive(Debug, Clone)]
pub struct Limits {
    pub files: usize,
    /// One file, unpacked: the most memory a reading takes.
    pub file_bytes: u64,
    pub total_bytes: u64,
    /// The most a file over 1 MiB, or an archive over 64 MiB, may grow when it is unpacked.
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            files: 20_000,
            file_bytes: 256 << 20,
            total_bytes: 2 << 30,
            ratio: 200,
        }
    }
}

/// What the archive says of a file.
struct Entry {
    name: String,
    method: u16,
    crc: u32,
    packed: u32,
    size: u32,
    at: u32,
}

impl Entry {
    /// The fields its two headers share, up to the length of the extra field (none).
    fn common(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(HEAD);
        for v in [VERSION, UTF8, self.method, 0, DATE] {
            b.extend(v.to_le_bytes());
        }
        for v in [self.crc, self.packed, self.size, self.name.len() as u32] {
            b.extend(v.to_le_bytes());
        }
        b
    }

    fn local(&self) -> Vec<u8> {
        [LOCAL, &self.common(), self.name.as_bytes()].concat()
    }

    fn central(&self) -> Vec<u8> {
        // Made by Unix, so that the mode is read: a plain file, 0644.
        let by = (3u16 << 8 | VERSION).to_le_bytes();
        let mode = (0o100_644u32 << 16).to_le_bytes();
        let at = self.at.to_le_bytes();
        let name = self.name.as_bytes();
        [CENTRAL, &by, &self.common(), &[0; 6], &mode, &at, name].concat()
    }
}

/// What follows the last file: the directory, then the end of the archive.
fn tail(entries: &[Entry], at: u32) -> Vec<u8> {
    let mut b: Vec<u8> = entries.iter().flat_map(Entry::central).collect();
    let size = b.len() as u32;
    b.extend(END);
    b.extend([0; 4]);
    for _ in 0..2 {
        b.extend((entries.len() as u16).to_le_bytes());
    }
    for v in [size, at] {
        b.extend(v.to_le_bytes());
    }
    b.extend([0; 2]);
    b
}

fn crc(b: &[u8]) -> u32 {
    let mut c = Crc::new();
    c.update(b);
    c.sum()
}

/// A name as every system compares it: macOS ignores how an accent is written, macOS and Windows ignore the case.
pub(crate) fn folded(name: &str) -> String {
    let nfd = icu_normalizer::DecomposingNormalizerBorrowed::new_nfd();
    let one = nfd.normalize(name).to_uppercase().to_lowercase();
    nfd.normalize(&one).into_owned()
}

/// The names already taken, as every system compares them.
#[derive(Default)]
struct Names {
    files: HashSet<String>,
    folders: HashSet<String>,
}

impl Names {
    /// Takes `name`; why it cannot be with the others, or `None`.
    fn take(&mut self, name: &str) -> Option<&'static str> {
        let name = folded(name);
        let parents: Vec<String> = name
            .match_indices('/')
            .map(|(i, _)| name[..i].to_string())
            .collect();
        let both = parents.iter().any(|p| self.files.contains(p)) || self.folders.contains(&name);
        self.folders.extend(parents);
        if !self.files.insert(name) {
            return Some("the same file as another one on a system that ignores the case or how an accent is written");
        }
        both.then_some("a file and a folder at once")
    }
}

/// The archive of `files`.
pub fn write(files: &Files) -> Result<Vec<u8>> {
    let limits = Limits::default();
    let mut names = Names::default();
    let mut total = 0;
    for (name, data) in files {
        total += data.len() as u64;
        let large = data.len() as u64 > limits.file_bytes;
        let why = path_problem(name)
            .or_else(|| names.take(name))
            .or_else(|| large.then_some("over 256 MiB"));
        if let Some(why) = why {
            return Err(Error::other(format!("{name}: {why}")));
        }
    }
    if files.len() > limits.files || total > limits.total_bytes {
        return Err(Error::other("over 20 000 files or 2 GiB"));
    }
    let list: Vec<(&String, &Vec<u8>)> = files.iter().collect();
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 8);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let packed: Vec<std::sync::Mutex<Option<Result<Vec<u8>>>>> =
        list.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some((_, data)) = list.get(i) else { break };
                let mut e = DeflateEncoder::new(Vec::new(), Compression::new(6));
                let done = e.write_all(data).and_then(|()| e.finish());
                *packed[i].lock().unwrap_or_else(|p| p.into_inner()) = Some(done);
            });
        }
    });
    let (mut out, mut entries) = (Vec::new(), Vec::new());
    for ((name, data), done) in list.iter().zip(packed) {
        let deflated = done
            .into_inner()
            .unwrap_or_else(|p| p.into_inner())
            .unwrap_or_else(|| Err(Error::other("a file was not packed")))?;
        // A file already compressed is stored as it is.
        let (method, body): (u16, &[u8]) = if deflated.len() < data.len() {
            (8, &deflated)
        } else {
            (0, data)
        };
        let e = Entry {
            name: name.to_string(),
            method,
            crc: crc(data),
            packed: body.len() as u32,
            size: data.len() as u32,
            at: out.len() as u32,
        };
        out.extend(e.local());
        out.extend(body);
        entries.push(e);
    }
    out.extend(tail(&entries, out.len() as u32));
    Ok(out)
}

/// A refusal: a code, the entry it is about, what is wrong.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub code: &'static str,
    pub path: String,
    pub message: String,
}

fn no(code: &'static str, path: &str, message: impl Into<String>) -> Refusal {
    // A name someone chose is shown without its control characters.
    let shown: String = path
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(200)
        .collect();
    Refusal {
        code,
        path: shown,
        message: message.into(),
    }
}

/// The names Windows keeps for its devices.
const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "conin$", "conout$"];

/// What is wrong with a path of an archive, or `None`: relative, `/` between its parts, the same file on every system.
pub fn path_problem(p: &str) -> Option<&'static str> {
    if p.is_empty() || p.len() > 240 {
        return Some("empty or longer than 240 bytes");
    }
    if p.starts_with('/') {
        return Some("absolute");
    }
    if p.contains('\\') {
        return Some("written with a backslash");
    }
    if p.chars()
        .any(|c| c.is_control() || "<>:\"|?*#%".contains(c))
    {
        return Some("a character no system or no address takes as it is (< > : \" | ? * # % or a control character)");
    }
    for part in p.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Some("an empty, `.` or `..` part");
        }
        if part.ends_with('.') || part.ends_with(' ') || part.starts_with(' ') {
            return Some("a part that starts or ends with a space, or ends with a dot");
        }
        let stem = part.split('.').next().unwrap_or("").to_lowercase();
        let port = (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.chars().count() == 4
            && stem.ends_with(|c: char| c.is_ascii_digit() || "¹²³".contains(c));
        if port || DEVICES.contains(&stem.as_str()) {
            return Some("a name Windows keeps for a device");
        }
    }
    None
}

/// Fills `b`, or says the archive is cut.
fn fill(r: &mut impl Read, b: &mut [u8]) -> std::result::Result<(), Refusal> {
    r.read_exact(b)
        .map_err(|_| no("zip_invalid", "", "not a zip, or a zip cut"))
}

/// Reads the archive `r` once, from its first byte to its last, and hands its files one at a time (never two in memory);
/// or every reason to refuse it. What was handed before a refusal is not to be used.
pub fn read(
    mut r: impl BufRead,
    limits: &Limits,
    mut each: impl FnMut(&str, Vec<u8>),
) -> std::result::Result<(), Vec<Refusal>> {
    let (mut wrong, mut entries, mut names) = (Vec::new(), Vec::new(), Names::default());
    let (mut at, mut total) = (0u64, 0u64);
    let mut head = [0u8; HEAD];
    loop {
        let next = fill(&mut r, &mut head[..4]).and_then(|()| {
            if &head[..4] != LOCAL {
                return Ok(None);
            }
            if entries.len() == limits.files {
                let m = format!("{} at most", limits.files);
                return Err(no("too_many_files", "", m));
            }
            let e = header(&mut r, &mut head, at)?;
            if let Some(why) = path_problem(&e.name) {
                wrong.push(no("path_invalid", &e.name, why));
            }
            if let Some(why) = names.take(&e.name) {
                wrong.push(no("duplicate", &e.name, why));
            }
            total += u64::from(e.size);
            content(&mut r, limits, &e, total).map(|data| Some((e, data)))
        });
        match next {
            Ok(Some((e, data))) => {
                each(&e.name, data);
                at += (HEAD + e.name.len()) as u64 + u64::from(e.packed);
                entries.push(e);
            }
            Ok(None) => break,
            // The place of the next file is lost.
            Err(e) => {
                wrong.push(e);
                return Err(wrong);
            }
        }
    }
    let end = tail(&entries, at as u32);
    let mut said = head[..4].to_vec();
    let read = r.take(end.len() as u64).read_to_end(&mut said);
    if entries.is_empty() || at > u32::MAX.into() || read.is_err() || said != end {
        wrong.push(no("zip_invalid", "", "it does not end as an export does: cut, made or changed by another program, or holding more than its files"));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong)
    }
}

/// The header whose signature was just read in `head`, `at` bytes from the start.
fn header(
    r: &mut impl Read,
    head: &mut [u8; HEAD],
    at: u64,
) -> std::result::Result<Entry, Refusal> {
    fill(r, &mut head[4..])?;
    let short = |i: usize| u16::from_le_bytes([head[i], head[i + 1]]);
    let long = |i: usize| u32::from(short(i)) | u32::from(short(i + 2)) << 16;
    let mut name = vec![0; short(26).into()];
    fill(r, &mut name)?;
    let e = Entry {
        name: String::from_utf8(name).map_err(|e| {
            let shown = String::from_utf8_lossy(e.as_bytes()).into_owned();
            no("path_invalid", &shown, "not UTF-8")
        })?,
        method: short(8),
        crc: long(14),
        packed: long(18),
        size: long(22),
        at: at as u32,
    };
    if !matches!(e.method, 0 | 8) || e.local()[..HEAD] != head[..] {
        return Err(no(
            "zip_invalid",
            &e.name,
            "not written as an export writes it: another program made or changed this archive",
        ));
    }
    Ok(e)
}

/// The content of `e`, `total` bytes being unpacked with it. The bounds are judged before a byte is.
fn content(
    r: &mut impl BufRead,
    limits: &Limits,
    e: &Entry,
    total: u64,
) -> std::result::Result<Vec<u8>, Refusal> {
    let bad = |m: &str| no("zip_invalid", &e.name, m);
    let (packed, size) = (u64::from(e.packed), u64::from(e.size));
    if size > limits.file_bytes {
        let m = format!("{size} bytes once unpacked, {} at most", limits.file_bytes);
        return Err(no("too_large", &e.name, m));
    }
    let grows = |size: u64, packed: u64| size / packed.max(1) > limits.ratio;
    let read = u64::from(e.at) + packed;
    if total > limits.total_bytes
        || (size > 1 << 20 && grows(size, packed))
        || (total > 64 << 20 && grows(total, read))
    {
        let m = format!("{packed} bytes that unpack to {size}, {total} in all so far");
        return Err(no("bomb", &e.name, m));
    }
    let mut data = Vec::new();
    let mut body = r.take(packed);
    // One byte more than said is enough to know the size lies.
    let done = if e.method == 0 {
        (&mut body).take(size + 1).read_to_end(&mut data)
    } else {
        DeflateDecoder::new(&mut body)
            .take(size + 1)
            .read_to_end(&mut data)
    };
    done.map_err(|_| bad("its content does not unpack"))?;
    if data.len() as u64 != size || body.limit() != 0 {
        return Err(no("bomb", &e.name, "its content is not the size it says"));
    }
    if crc(&data) != e.crc {
        return Err(bad("its content is not the one packed (checksum)"));
    }
    Ok(data)
}
