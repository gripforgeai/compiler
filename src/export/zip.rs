//! The archive itself. [`write`] gives the same bytes for the same files: sorted by path, one date (1980-01-01, the
//! first a zip can say), one compressor. [`read`] trusts nothing of an archive someone sends: the names, the sizes, the
//! place of each file and its checksum are all verified, and nothing is unpacked past the limits.
//! No ZIP64: an archive stays under 4 GiB and 65 535 files.

use super::Files;
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression, Crc};
use std::collections::HashMap;
use std::io::{Error, Read, Result, Write};

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// 1980-01-01 00:00.
const DATE: u16 = 0x0021;
/// The name is UTF-8.
const UTF8: u16 = 1 << 11;

/// What [`read`] accepts.
#[derive(Debug, Clone)]
pub struct Limits {
    pub files: usize,
    pub file_bytes: u64,
    pub total_bytes: u64,
    /// The most a file over 1 MiB may grow when it is unpacked.
    pub ratio: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            files: 20_000,
            file_bytes: 512 << 20,
            total_bytes: 2 << 30,
            ratio: 200,
        }
    }
}

fn crc(b: &[u8]) -> u32 {
    let mut c = Crc::new();
    c.update(b);
    c.sum()
}

/// The archive of `files`.
pub fn write(files: &Files) -> Result<Vec<u8>> {
    if files.len() >= 0xffff {
        return Err(Error::other("too many files for a zip (65 534 at most)"));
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
    let (mut out, mut central) = (Vec::new(), Vec::new());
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
        let at = out.len();
        if at + body.len() + central.len() + name.len() + 256 > u32::MAX as usize
            || data.len() > u32::MAX as usize
        {
            return Err(Error::other("the archive is over 4 GiB"));
        }
        let mut common = Vec::new();
        for v in [UTF8, method, 0, DATE] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc(data), body.len() as u32, data.len() as u32] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend(0u16.to_le_bytes());
        out.extend(LOCAL.to_le_bytes());
        out.extend(20u16.to_le_bytes());
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(body);
        central.extend(CENTRAL.to_le_bytes());
        // Made by Unix, so that the mode below is read: a plain file, 0644.
        central.extend((3u16 << 8 | 20).to_le_bytes());
        central.extend(20u16.to_le_bytes());
        central.extend(&common);
        central.extend([0u8; 6]);
        central.extend((0o100_644u32 << 16).to_le_bytes());
        central.extend((at as u32).to_le_bytes());
        central.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&central);
    out.extend(END.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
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

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

struct Entry {
    name: String,
    dir: bool,
    flags: usize,
    method: usize,
    crc: u32,
    packed: u64,
    size: u64,
    at: usize,
}

/// One line of the central directory at `at`: the entry and where the next one starts.
fn entry(b: &[u8], at: usize) -> std::result::Result<(Entry, usize), Refusal> {
    let cut = || {
        no(
            "zip_invalid",
            "",
            "the central directory is cut or malformed",
        )
    };
    let long = |i| u32_at(b, at + i).ok_or_else(cut);
    let short = |i| u16_at(b, at + i).ok_or_else(cut);
    if long(0)? != CENTRAL {
        return Err(cut());
    }
    let (n, extra, comment) = (short(28)?, short(30)?, short(32)?);
    let raw = b.get(at + 46..at + 46 + n).ok_or_else(cut)?;
    let end = at + 46 + n + extra + comment;
    if end > b.len() {
        return Err(cut());
    }
    let name = std::str::from_utf8(raw)
        .map_err(|_| no("path_invalid", &String::from_utf8_lossy(raw), "not UTF-8"))?
        .to_string();
    let dir = name.ends_with('/');
    // The kind of the file in its Unix mode, whatever system the archive says it comes from: a link, a device, a pipe
    // never comes in.
    let kind = (long(38)? >> 16) & 0o170_000;
    if !matches!(kind, 0 | 0o100_000 | 0o040_000) {
        return Err(no("link", &name, "a link or a special file"));
    }
    if kind != 0 && (kind == 0o040_000) != dir {
        return Err(no(
            "zip_invalid",
            &name,
            "a folder said to be a file, or the reverse",
        ));
    }
    let flags = short(8)?;
    if flags & 1 != 0 || flags & (1 << 6) != 0 || flags & (1 << 13) != 0 {
        return Err(no("encrypted", &name, "encrypted"));
    }
    let method = short(10)?;
    if method != 0 && method != 8 {
        return Err(no(
            "zip_unsupported",
            &name,
            format!("compression method {method}: only stored and deflated files are read"),
        ));
    }
    let (packed, size, start) = (long(20)?, long(24)?, long(42)?);
    if [packed, size, start].contains(&u32::MAX) || short(34)? != 0 {
        return Err(no("zip_unsupported", &name, "ZIP64 or several volumes"));
    }
    Ok((
        Entry {
            name,
            dir,
            flags,
            method,
            crc: long(16)?,
            packed: packed.into(),
            size: size.into(),
            at: start as usize,
        },
        end,
    ))
}

/// The files of the archive `b`, or every reason to refuse it.
pub fn read(b: &[u8], limits: &Limits) -> std::result::Result<Files, Vec<Refusal>> {
    let one = |r: Refusal| vec![r];
    let from = b.len().saturating_sub(22 + 0xffff);
    let end = (from..=b.len().saturating_sub(22))
        .rev()
        .find(|&i| {
            u32_at(b, i) == Some(END) && u16_at(b, i + 20).map(|c| i + 22 + c) == Some(b.len())
        })
        .ok_or_else(|| one(no("zip_invalid", "", "not a zip, or a zip cut")))?;
    let get = |i| u16_at(b, end + i).unwrap_or(0);
    let long = |i| u32_at(b, end + i).unwrap_or(u32::MAX);
    let (count, size, start) = (get(10), long(12) as usize, long(16) as usize);
    if get(4) != 0 || get(6) != 0 || get(8) != count || count == 0xffff || long(16) == u32::MAX {
        return Err(one(no("zip_unsupported", "", "ZIP64 or several volumes")));
    }
    // Nothing before nor between: a file that is also something else is not an export.
    if start.checked_add(size) != Some(end) {
        return Err(one(no(
            "zip_invalid",
            "",
            "the central directory is not where the end of the archive says",
        )));
    }
    if count > limits.files {
        return Err(one(no(
            "too_many_files",
            "",
            format!("{count} files, {} at most", limits.files),
        )));
    }
    let (mut entries, mut wrong) = (Vec::new(), Vec::new());
    let mut at = start;
    for _ in 0..count {
        // A line that cannot be read leaves the next ones unknown.
        let (e, next) = entry(&b[..end], at).map_err(one)?;
        entries.push(e);
        at = next;
    }
    if at != end {
        wrong.push(no(
            "zip_invalid",
            "",
            "the central directory holds more than its files",
        ));
    }
    let mut total = 0u64;
    let mut seen: HashMap<String, String> = HashMap::new();
    for e in &entries {
        let path = e.name.strip_suffix('/').unwrap_or(&e.name);
        if let Some(why) = path_problem(path) {
            wrong.push(no("path_invalid", &e.name, why));
        }
        if let Some(other) = seen.insert(path.to_lowercase(), e.name.clone()) {
            wrong.push(no(
                "duplicate",
                &e.name,
                format!("the same file as {other} on a system that ignores the case"),
            ));
        }
        total += e.size;
        if e.dir && (e.size > 0 || e.packed > 0) {
            wrong.push(no("zip_invalid", &e.name, "a folder with a content"));
        }
        if e.size > limits.file_bytes {
            wrong.push(no(
                "too_large",
                &e.name,
                format!(
                    "{} bytes once unpacked, {} at most",
                    e.size, limits.file_bytes
                ),
            ));
        }
        if e.size > 1 << 20 && e.size / e.packed.max(1) > limits.ratio {
            wrong.push(no(
                "bomb",
                &e.name,
                format!("{} bytes that unpack to {}", e.packed, e.size),
            ));
        }
    }
    // A file is never also a folder of another one.
    for e in &entries {
        let path = e.name.strip_suffix('/').unwrap_or(&e.name).to_lowercase();
        for (i, _) in path.match_indices('/') {
            if seen.get(&path[..i]).is_some_and(|f| !f.ends_with('/')) {
                wrong.push(no(
                    "duplicate",
                    &e.name,
                    format!("{} is a file and a folder", &path[..i]),
                ));
            }
        }
    }
    if total > limits.total_bytes {
        wrong.push(no(
            "bomb",
            "",
            format!(
                "{total} bytes once unpacked, {} at most",
                limits.total_bytes
            ),
        ));
    }
    if !wrong.is_empty() {
        return Err(wrong);
    }
    let mut files = Files::new();
    let mut spans = Vec::new();
    for e in &entries {
        match content(b, start, e, &mut spans) {
            Ok(Some(data)) => {
                files.insert(e.name.clone(), data);
            }
            Ok(None) => {}
            Err(r) => wrong.push(r),
        }
    }
    // Two files on the same bytes: how a small archive says it holds a lot.
    spans.sort_unstable();
    for w in spans.windows(2) {
        if w[0].1 > w[1].0 {
            wrong.push(no(
                "bomb",
                "",
                "two files share the same bytes of the archive",
            ));
            break;
        }
    }
    if wrong.is_empty() {
        Ok(files)
    } else {
        Err(wrong)
    }
}

/// The content of an entry, its local header compared to the central one; `None` for a folder.
fn content(
    b: &[u8],
    limit: usize,
    e: &Entry,
    spans: &mut Vec<(usize, usize)>,
) -> std::result::Result<Option<Vec<u8>>, Refusal> {
    let bad = |m: &str| no("zip_invalid", &e.name, m);
    let head = b
        .get(e.at..limit)
        .filter(|h| u32_at(h, 0) == Some(LOCAL) && h.len() >= 30)
        .ok_or_else(|| bad("its header is not where the directory says"))?;
    let (n, extra) = (u16_at(head, 26).unwrap_or(0), u16_at(head, 28).unwrap_or(0));
    if head.get(30..30 + n) != Some(e.name.as_bytes()) {
        return Err(bad("its header gives it another name"));
    }
    let same = u16_at(head, 8) == Some(e.method)
        && u16_at(head, 6).map(|f| f & 1) == Some(0)
        // The sizes come after the file when bit 3 is set: only the directory is read then.
        && (e.flags & 8 != 0
            || (u32_at(head, 18) == Some(e.packed as u32)
                && u32_at(head, 22) == Some(e.size as u32)
                && u32_at(head, 14) == Some(e.crc)));
    if !same {
        return Err(bad("its header and the directory do not say the same"));
    }
    let from = 30 + n + extra;
    let packed = head
        .get(from..from + e.packed as usize)
        .ok_or_else(|| bad("cut"))?;
    spans.push((e.at, e.at + from + packed.len()));
    if e.dir {
        return Ok(None);
    }
    let mut data = Vec::new();
    if e.method == 0 {
        data.extend_from_slice(packed);
    } else {
        // One byte more than said is enough to know the size lies.
        DeflateDecoder::new(packed)
            .take(e.size + 1)
            .read_to_end(&mut data)
            .map_err(|_| bad("its content does not unpack"))?;
    }
    if data.len() as u64 != e.size {
        return Err(no("bomb", &e.name, "its content is not the size it says"));
    }
    if crc(&data) != e.crc {
        return Err(bad("its content is not the one packed (checksum)"));
    }
    Ok(Some(data))
}
