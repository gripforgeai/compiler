//! Change a JSON text in place, keeping everything else as written: the order of the keys, the layout, the unknown
//! fields. Used to rewrite a project file (`<name>.gripforge`) or a sub-scene it names after an edit with the smallest
//! diff (crate::ops): only the bytes of the changed value move. A small parser that keeps the byte span of every value; no other dependency.
//!
//! A project file is JSON with comments ([`parse_project`]: `// …` to the end of the line, `/* … */`, never a trailing
//! comma), so a person or an AI explains its data in place. An edit keeps them: they sit between the values, which are
//! the only bytes that move; an item added after a member goes after the comment that ends its line, a removed item
//! takes the comment lines just above it and the one that ends its line.

use std::borrow::Cow;

use serde_json::Value as Json;

/// Where the comments of a JSON text are (`// …` up to the end of the line, the end of the line left out; `/* … */`), as
/// byte spans, strings left out (an URL keeps its `//`). An unterminated `/*` is not one: the JSON reader then says where.
fn comment_spans(text: &str) -> Vec<(usize, usize)> {
    let b = text.as_bytes();
    let (mut out, mut i, mut in_str) = (Vec::new(), 0, false);
    while i < b.len() {
        let c = b[i];
        if in_str {
            match c {
                b'\\' => i += 2,
                b'"' => {
                    in_str = false;
                    i += 1
                }
                _ => i += 1,
            }
            continue;
        }
        match (c, b.get(i + 1)) {
            (b'"', _) => {
                in_str = true;
                i += 1
            }
            (b'/', Some(b'/')) => {
                let end = text[i..].find('\n').map_or(b.len(), |n| i + n);
                out.push((i, end));
                i = end;
            }
            (b'/', Some(b'*')) => match text[i + 2..].find("*/") {
                Some(n) => {
                    out.push((i, i + 2 + n + 2));
                    i += 2 + n + 2;
                }
                None => break,
            },
            _ => i += 1,
        }
    }
    out
}

/// The text with its comments blanked: every byte of a comment becomes a space, its line ends stay, so a line and a
/// column still name the same place. Borrowed when the text has none.
pub fn strip_comments(text: &str) -> Cow<'_, str> {
    let spans = comment_spans(text);
    if spans.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = text.as_bytes().to_vec();
    for (a, z) in spans {
        for c in &mut out[a..z] {
            if !matches!(*c, b'\n' | b'\r') {
                *c = b' ';
            }
        }
    }
    Cow::Owned(String::from_utf8(out).expect("only whole comments are blanked"))
}

/// The comments of a JSON text, as written (an edit that would lose one is refused, crate::ops).
pub fn comments(text: &str) -> Vec<&str> {
    comment_spans(text)
        .into_iter()
        .map(|(a, z)| &text[a..z])
        .collect()
}

/// A project file (`<name>.gripforge`), a file it includes or a scene file it names, read: JSON with comments (`// …` to
/// the end of the line, `/* … */`), no trailing comma. The one reader of these texts in Rust (gripforge-build,
/// game.engine, dev.builder, the reference reader of the kits repository): an error keeps its line and column.
pub fn parse_project(text: &str) -> Result<Json, serde_json::Error> {
    serde_json::from_str(&strip_comments(text))
}

/// A value of the text and where it is.
#[derive(Clone, Debug)]
pub struct Span {
    /// The first byte of the value.
    pub start: usize,
    /// The byte after the value.
    pub end: usize,
    /// What it holds.
    pub kind: Kind,
}

/// The shape of a value.
#[derive(Clone, Debug)]
pub enum Kind {
    /// An object: its members in the order of the text.
    Object(Vec<(String, Span)>),
    /// An array: its items in order.
    Array(Vec<Span>),
    /// A string, a number, `true`, `false` or `null`.
    Scalar,
}

/// One step down a JSON value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seg {
    /// A member of an object.
    Key(String),
    /// An item of an array.
    Index(usize),
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    /// Blanks and comments (the text was read by [`parse_project`] first: a comment is closed).
    fn ws(&mut self) {
        loop {
            while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            }
            match (self.b.get(self.i), self.b.get(self.i + 1)) {
                (Some(b'/'), Some(b'/')) => {
                    while self.i < self.b.len() && self.b[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                (Some(b'/'), Some(b'*')) => {
                    self.i += 2;
                    while self.i < self.b.len() && !self.b[self.i..].starts_with(b"*/") {
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.b.len());
                }
                _ => return,
            }
        }
    }
    fn string(&mut self) -> Result<(), String> {
        self.i += 1;
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    return Ok(());
                }
                _ => self.i += 1,
            }
        }
        Err("unterminated string".into())
    }
    fn value(&mut self) -> Result<Span, String> {
        self.ws();
        let start = self.i;
        let kind = match self.b.get(self.i) {
            Some(b'{') => {
                self.i += 1;
                let mut members = Vec::new();
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b'}') {
                        self.i += 1;
                        break;
                    }
                    if self.b.get(self.i) != Some(&b'"') {
                        return Err(format!("a key expected at byte {}", self.i));
                    }
                    let k0 = self.i;
                    self.string()?;
                    let key: String =
                        serde_json::from_slice(&self.b[k0..self.i]).map_err(|e| e.to_string())?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err(format!(": expected at byte {}", self.i));
                    }
                    self.i += 1;
                    members.push((key, self.value()?));
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(format!(", or }} expected at byte {}", self.i)),
                    }
                }
                Kind::Object(members)
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.ws();
                    if self.b.get(self.i) == Some(&b']') {
                        self.i += 1;
                        break;
                    }
                    items.push(self.value()?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(format!(", or ] expected at byte {}", self.i)),
                    }
                }
                Kind::Array(items)
            }
            Some(b'"') => {
                self.string()?;
                Kind::Scalar
            }
            Some(_) => {
                while self.i < self.b.len()
                    && !matches!(
                        self.b[self.i],
                        b',' | b'}' | b']' | b'/' | b' ' | b'\t' | b'\n' | b'\r'
                    )
                {
                    self.i += 1;
                }
                if self.i == start {
                    return Err(format!("a value expected at byte {start}"));
                }
                Kind::Scalar
            }
            None => return Err("unexpected end of the text".into()),
        };
        Ok(Span {
            start,
            end: self.i,
            kind,
        })
    }
}

/// Parse a JSON text with comments ([`parse_project`]), keeping the span of every value.
pub fn parse(text: &str) -> Result<Span, String> {
    parse_project(text).map_err(|e| e.to_string())?;
    let mut p = P {
        b: text.as_bytes(),
        i: 0,
    };
    p.value()
}

/// The keys written twice in one object of a JSON text with comments, each by its place (`data.scenes[0].id`): the
/// readers keep the last value without a word, so what the first one said is lost. Empty when the text is not JSON.
pub fn duplicate_keys(text: &str) -> Vec<String> {
    fn walk(v: &Span, at: &str, out: &mut Vec<String>) {
        match &v.kind {
            Kind::Object(members) => {
                let mut seen = std::collections::BTreeSet::new();
                for (k, x) in members {
                    let sep = if at.is_empty() { "" } else { "." };
                    let here = format!("{at}{sep}{k}");
                    if !seen.insert(k) {
                        out.push(here.clone());
                    }
                    walk(x, &here, out);
                }
            }
            Kind::Array(items) => {
                for (i, x) in items.iter().enumerate() {
                    walk(x, &format!("{at}[{i}]"), out);
                }
            }
            Kind::Scalar => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(root) = parse(text) {
        walk(&root, "", &mut out);
    }
    out
}

/// The value at `path`, or `None`.
pub fn find<'a>(root: &'a Span, path: &[Seg]) -> Option<&'a Span> {
    let mut v = root;
    for s in path {
        v = match (&v.kind, s) {
            (Kind::Object(m), Seg::Key(k)) => &m.iter().find(|(x, _)| x == k)?.1,
            (Kind::Array(a), Seg::Index(i)) => a.get(*i)?,
            _ => return None,
        };
    }
    Some(v)
}

fn line_indent(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let lead = &text[line..at];
    let n = lead.len() - lead.trim_start_matches([' ', '\t']).len();
    &lead[..n]
}

/// The JSON of a value, on one line when short, else laid out under `indent`.
pub fn render(v: &Json, indent: &str) -> String {
    layout_value(v, indent, 100)
}

/// A whole file as GripForge writes it: two spaces, a value on one line when it holds in 80 characters (a position,
/// a short node), else one member per line. Read well by a person, an AI and a diff.
pub fn to_text(v: &Json) -> String {
    format!("{}\n", layout_value(v, "", 80))
}

fn layout_value(v: &Json, indent: &str, width: usize) -> String {
    let compact = one_line(v);
    if compact.len() + indent.len() <= width || !(v.is_object() || v.is_array()) {
        return compact;
    }
    let inner = format!("{indent}  ");
    let parts: Vec<String> = match v {
        Json::Object(o) => o
            .iter()
            .map(|(k, x)| {
                format!(
                    "{inner}{}: {}",
                    Json::String(k.clone()),
                    layout_value(x, &inner, width)
                )
            })
            .collect(),
        Json::Array(a) => a
            .iter()
            .map(|x| format!("{inner}{}", layout_value(x, &inner, width)))
            .collect(),
        _ => unreachable!("scalars are compact"),
    };
    let (open, close) = if v.is_object() {
        ("{", "}")
    } else {
        ("[", "]")
    };
    format!("{open}\n{}\n{indent}{close}", parts.join(",\n"))
}

fn one_line(v: &Json) -> String {
    match v {
        Json::Object(o) if o.is_empty() => "{}".into(),
        Json::Object(o) => format!(
            "{{ {} }}",
            o.iter()
                .map(|(k, v)| format!("{}: {}", Json::String(k.clone()), one_line(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Json::Array(a) => format!(
            "[{}]",
            a.iter().map(one_line).collect::<Vec<_>>().join(", ")
        ),
        other => other.to_string(),
    }
}

/// Replace the value at `path` (which exists).
pub fn replace(text: &str, root: &Span, path: &[Seg], v: &Json) -> Option<String> {
    let s = find(root, path)?;
    let indent = line_indent(text, s.start).to_string();
    // A value laid out on several lines keeps that layout, so only its changed lines differ.
    if text[s.start..s.end].contains('\n') && (v.is_array() || v.is_object()) {
        let out = layout_value(v, &indent, 0);
        return Some(format!("{}{out}{}", &text[..s.start], &text[s.end..]));
    }
    Some(format!(
        "{}{}{}",
        &text[..s.start],
        render(v, &indent),
        &text[s.end..]
    ))
}

/// How the members of a container are laid out: on their own lines (and with which indent) or on one line.
fn layout(text: &str, c: &Span, first: Option<&Span>) -> Option<String> {
    if !text[c.start..c.end].contains('\n') {
        return None;
    }
    Some(match first {
        Some(f) => line_indent(text, f.start).to_string(),
        None => format!("{}  ", line_indent(text, c.start)),
    })
}

/// Set `key` in the object at `path`: replaced when it exists, else added after the last member.
pub fn set_key(text: &str, root: &Span, path: &[Seg], key: &str, v: &Json) -> Option<String> {
    let obj = find(root, path)?;
    let Kind::Object(m) = &obj.kind else {
        return None;
    };
    if m.iter().any(|(k, _)| k == key) {
        let mut p = path.to_vec();
        p.push(Seg::Key(key.into()));
        return replace(text, root, &p, v);
    }
    let k = Json::String(key.into());
    match (layout(text, obj, m.first().map(|x| &x.1)), m.last()) {
        (Some(ind), Some((_, last))) => {
            let c = after_line_comment(text, last.end);
            Some(format!(
                "{},{}\n{ind}{k}: {}{}",
                &text[..last.end],
                &text[last.end..c],
                render(v, &ind),
                &text[c..]
            ))
        }
        (None, Some((_, last))) => Some(format!(
            "{}, {k}: {}{}",
            &text[..last.end],
            render(v, ""),
            &text[last.end..]
        )),
        (_, None) => Some(format!(
            "{}{{ {k}: {} }}{}",
            &text[..obj.start],
            render(v, line_indent(text, obj.start)),
            &text[obj.end..]
        )),
    }
}

/// Insert an item in the array at `path`, before `index` (at the end when `index` is its length or more).
pub fn insert_item(
    text: &str,
    root: &Span,
    path: &[Seg],
    index: usize,
    v: &Json,
) -> Option<String> {
    let arr = find(root, path)?;
    let Kind::Array(items) = &arr.kind else {
        return None;
    };
    let lay = layout(text, arr, items.first());
    if items.is_empty() {
        let ind = line_indent(text, arr.start).to_string();
        let body = render(v, &format!("{ind}  "));
        let out = if body.contains('\n') {
            format!("[\n{ind}  {body}\n{ind}]")
        } else {
            format!("[{body}]")
        };
        return Some(format!("{}{out}{}", &text[..arr.start], &text[arr.end..]));
    }
    let ind = lay.clone().unwrap_or_default();
    let body = render(v, &ind);
    if index < items.len() {
        // On its own lines, before the comment lines that sit above the item.
        if let (Some(_), Some(ls)) = (&lay, own_lines_start(text, items[index].start)) {
            return Some(format!("{}{ind}{body},\n{}", &text[..ls], &text[ls..]));
        }
        let at = items[index].start;
        let sep = if lay.is_some() {
            format!(",\n{ind}")
        } else {
            ", ".into()
        };
        Some(format!("{}{body}{sep}{}", &text[..at], &text[at..]))
    } else {
        let at = items[items.len() - 1].end;
        if lay.is_some() {
            let c = after_line_comment(text, at);
            return Some(format!(
                "{},{}\n{ind}{body}{}",
                &text[..at],
                &text[at..c],
                &text[c..]
            ));
        }
        Some(format!("{}, {body}{}", &text[..at], &text[at..]))
    }
}

/// Remove the item `index` of the array at `path`, with its separator.
pub fn remove_item(text: &str, root: &Span, path: &[Seg], index: usize) -> Option<String> {
    let arr = find(root, path)?;
    let Kind::Array(items) = &arr.kind else {
        return None;
    };
    let it = items.get(index)?;
    if items.len() > 1 && layout(text, arr, items.first()).is_some() {
        if let Some(out) = remove_lines(text, items, index) {
            return Some(out);
        }
    }
    let (from, to) = if items.len() == 1 {
        (arr.start + 1, arr.end - 1)
    } else if index + 1 < items.len() {
        (it.start, items[index + 1].start)
    } else {
        (items[index - 1].end, it.end)
    };
    Some(format!("{}{}", &text[..from], &text[to..]))
}

/// The end of the `// …` comment that ends the line after `at` (`"a": 1 // why`), or `at`: what is added after a value
/// goes after its comment, the comma stays on the value.
fn after_line_comment(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    let t = rest.trim_start_matches([' ', '\t']);
    if t.starts_with("//") {
        at + (rest.len() - t.len()) + t.find('\n').unwrap_or(t.len())
    } else {
        at
    }
}

/// The start of the lines of a value that begins its line: the comment lines right above it come with it (they speak
/// of it). `None` when something else is before it on its line.
fn own_lines_start(text: &str, start: usize) -> Option<usize> {
    let mut ls = text[..start].rfind('\n').map_or(0, |i| i + 1);
    if !text[ls..start].trim().is_empty() {
        return None;
    }
    while ls > 0 {
        let prev = text[..ls - 1].rfind('\n').map_or(0, |i| i + 1);
        let line = text[prev..ls - 1].trim();
        if !(line.starts_with("//") || (line.starts_with("/*") && line.ends_with("*/"))) {
            break;
        }
        ls = prev;
    }
    Some(ls)
}

/// An item on its own lines removed with its comment lines above, its comma and the comment that ends its line; the
/// comma before it too when it was the last. `None` when the item shares a line with something else.
fn remove_lines(text: &str, items: &[Span], index: usize) -> Option<String> {
    let it = &items[index];
    let from = own_lines_start(text, it.start)?;
    let skip = |at: usize| at + text[at..].len() - text[at..].trim_start_matches([' ', '\t']).len();
    let mut to = skip(it.end);
    let last = index + 1 == items.len();
    if !last {
        to = text[to..].starts_with(',').then_some(to + 1)?;
    }
    to = skip(after_line_comment(text, to));
    to += text[to..]
        .strip_prefix("\r\n")
        .map(|_| 2)
        .or_else(|| text[to..].starts_with('\n').then_some(1))?;
    if !last {
        return Some(format!("{}{}", &text[..from], &text[to..]));
    }
    // The last: the comma of the item before it goes too (the one written right after that item).
    let comma = skip(items[index - 1].end);
    if !text[comma..].starts_with(',') {
        return None;
    }
    Some(format!(
        "{}{}{}",
        &text[..comma],
        &text[comma + 1..from],
        &text[to..]
    ))
}
