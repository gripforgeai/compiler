//! What a file of the game's Rust makes the compiler read: `include!`, `include_str!`, `include_bytes!`, a module in a
//! file of its own, the assembler. The game is compiled after this build, on the same machine: a path there reads the
//! disk as a path of project.gripforge does, so it keeps the same rule (crate::reach). `env!` and `option_env!` write a
//! variable of that machine into the game: only those cargo makes from the package (`CARGO_PKG_...`) are let through.
//!
//! The path must be written as one plain string: what cannot be read here (`concat!`, a macro renamed or handed to
//! another macro) is refused, never let through.

use crate::reach::{shape_error, Reach};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One token of Rust source.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    /// An identifier (`r#x` as `x`), a keyword, a number.
    Word(String),
    /// Any other sign.
    Sign(char),
    /// A string, its value read; `None` when it is not one (bytes, an escape that does not exist).
    Text(Option<String>),
}

impl Token {
    pub fn is(&self, s: &str) -> bool {
        match self {
            Token::Word(w) => w == s,
            Token::Sign(c) => s.len() == c.len_utf8() && s.starts_with(*c),
            Token::Text(_) => false,
        }
    }
    pub fn word(&self) -> Option<&str> {
        match self {
            Token::Word(w) => Some(w),
            _ => None,
        }
    }
}

/// The tokens of Rust source: comments left out, strings and characters read as the language does (a `'"'` or a
/// `r"\"` does not open a string).
pub fn tokens(text: &str) -> Vec<Token> {
    let c: Vec<char> = text.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let word = |x: char| x.is_alphanumeric() || x == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '/' if at(i + 1) == '/' => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                let mut depth = 0;
                while i < c.len() {
                    match (c[i], at(i + 1)) {
                        ('/', '*') => {
                            depth += 1;
                            i += 2;
                        }
                        ('*', '/') => {
                            depth -= 1;
                            i += 2;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => i += 1,
                    }
                }
            }
            '"' => {
                let (t, end) = quoted(&c, i + 1);
                out.push(Token::Text(t));
                i = end;
            }
            // A character ('x', '\n', '\''), else a lifetime ('a): only its quote is left out.
            '\'' if at(i + 1) == '\\' => {
                i += 3;
                while i < c.len() && c[i] != '\'' {
                    i += 1;
                }
                i += 1;
            }
            '\'' if at(i + 2) == '\'' => i += 3,
            '\'' => i += 1,
            x if word(x) => {
                let from = i;
                while i < c.len() && word(c[i]) {
                    i += 1;
                }
                let w: String = c[from..i].iter().collect();
                let hashes = c[i..].iter().take_while(|x| **x == '#').count();
                let raw = matches!(w.as_str(), "r" | "br" | "cr");
                if raw && at(i + hashes) == '"' {
                    let from = i + hashes + 1;
                    let ends = |k: usize| {
                        c[k] == '"'
                            && c[k + 1..]
                                .iter()
                                .take(hashes)
                                .filter(|x| **x == '#')
                                .count()
                                == hashes
                    };
                    let end = (from..c.len()).find(|k| ends(*k)).unwrap_or(c.len());
                    out.push(Token::Text(
                        (w == "r").then(|| c[from..end].iter().collect()),
                    ));
                    i = end + 1 + hashes;
                } else if matches!(w.as_str(), "b" | "c") && at(i) == '"' {
                    i = quoted(&c, i + 1).1;
                    out.push(Token::Text(None));
                } else if w == "r" && hashes == 1 && word(at(i + 1)) {
                    i += 1; // r#name is name
                } else if !(w == "b" && at(i) == '\'') {
                    out.push(Token::Word(w));
                }
            }
            x => {
                if !x.is_whitespace() {
                    out.push(Token::Sign(x));
                }
                i += 1;
            }
        }
    }
    out
}

/// The string that starts at `i` (after its quote): its value and where it ends.
fn quoted(c: &[char], mut i: usize) -> (Option<String>, usize) {
    let mut out = Some(String::new());
    let mut push = |x: Option<char>| match (x, &mut out) {
        (Some(x), Some(s)) => s.push(x),
        _ => out = None,
    };
    while i < c.len() && c[i] != '"' {
        if c[i] != '\\' {
            push(Some(c[i]));
            i += 1;
            continue;
        }
        let kind = c.get(i + 1).copied().unwrap_or('\0');
        i += 2;
        match kind {
            'n' => push(Some('\n')),
            'r' => push(Some('\r')),
            't' => push(Some('\t')),
            '0' => push(Some('\0')),
            '\\' | '"' | '\'' => push(Some(kind)),
            '\n' => {
                while c.get(i).is_some_and(|x| x.is_whitespace()) {
                    i += 1;
                }
            }
            'x' => {
                let code: String = c[i.min(c.len())..].iter().take(2).collect();
                push(u8::from_str_radix(&code, 16).ok().map(char::from));
                i += 2;
            }
            'u' => {
                let code: String = c[i.min(c.len())..]
                    .iter()
                    .skip(1)
                    .take_while(|x| **x != '}' && **x != '"')
                    .collect();
                i += code.chars().count() + 2;
                let code = code.replace('_', "");
                push(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            _ => push(None),
        }
    }
    (out, i + 1)
}

/// Why the Rust of the game is refused: `(what it writes, why)`.
pub type Refusal = (String, &'static str);

/// Why a variable of the machine is refused (`source_environment`).
pub const ENVIRONMENT: &str = "would write a variable of the machine that compiles into the game";
/// The variables cargo makes from the Cargo.toml this build writes.
const PACKAGE: &str = "CARGO_PKG_";

const UNREAD: &str =
    "reads a file whose path is not written there as one plain string, so nobody can say which";
const RENAMED: &str =
    "is given another name or handed to a macro, so nobody can say which file it reads";
const ASSEMBLER: &str = "gives text to the assembler, which can read any file (.incbin)";
const MACRO_MODULE: &str = "is a module a macro writes, so nobody can say which file it reads";
const OWN_MODULE: &str =
    "holds a module in a file of its own: every file of the game's code is declared in sources";

/// The first thing the files of the game's Rust (each its real place and its text) make the compiler read out of
/// `reach`, through the files they include too: which file, and why.
pub fn first_out(files: &[(PathBuf, String)], reach: &Reach) -> Option<(usize, Refusal)> {
    let mut w = Walk {
        reach,
        macros: false,
        defined: false,
        seen: BTreeSet::new(),
    };
    let all = |w: &mut Walk| {
        w.seen.clear();
        (0..files.len()).find_map(|i| w.file(&files[i].1, &files[i].0, false).map(|r| (i, r)))
    };
    let found = all(&mut w);
    if found.is_some() || !w.defined {
        return found;
    }
    // A macro defined anywhere in the game may call the name it is given: read again, knowing there is one.
    w.macros = true;
    all(&mut w)
}

struct Walk<'a> {
    reach: &'a Reach,
    /// The game defines macros of its own (known at the second reading).
    macros: bool,
    /// One was met.
    defined: bool,
    seen: BTreeSet<PathBuf>,
}

impl Walk<'_> {
    fn file(&mut self, text: &str, file: &Path, included: bool) -> Option<Refusal> {
        if !self.seen.insert(file.to_path_buf()) {
            return None;
        }
        let t = tokens(text);
        self.defined |= t.iter().any(|x| x.is("macro_rules"));
        let is = |i: usize, s: &str| t.get(i).is_some_and(|x| x.is(s));
        let open = |i: usize| is(i, "(") || is(i, "[") || is(i, "{");
        let close = |i: usize| is(i, ")") || is(i, "]") || is(i, "}");
        let mut in_use = false;
        for i in 0..t.len() {
            in_use = t[i].is("use") || (in_use && !t[i].is(";"));
            let Some(w) = t[i].word() else { continue };
            let called = is(i + 1, "!") && open(i + 2);
            match w {
                "global_asm" | "naked_asm" => return Some((w.into(), ASSEMBLER)),
                "asm" if called || in_use || self.macros => return Some((w.into(), ASSEMBLER)),
                "include" | "include_str" | "include_bytes" if called => {
                    let ends = close(i + 4) || (is(i + 4, ",") && close(i + 5));
                    let Some(Token::Text(Some(path))) = t.get(i + 3).filter(|_| ends) else {
                        return Some((format!("{w}!"), UNREAD));
                    };
                    if let Some(r) = self.read(w, path, file) {
                        return Some(r);
                    }
                }
                "include_str" | "include_bytes" => return Some((format!("{w}!"), RENAMED)),
                // A name anyone may give (a field, a function), but where it can be the macro.
                "include" if in_use || self.macros => return Some((format!("{w}!"), RENAMED)),
                "env" | "option_env" if called => match t.get(i + 3) {
                    Some(Token::Text(Some(v))) if v.starts_with(PACKAGE) => {}
                    Some(Token::Text(Some(v))) => {
                        return Some((format!("{w}!({v:?})"), ENVIRONMENT))
                    }
                    _ => return Some((format!("{w}!"), ENVIRONMENT)),
                },
                // `env` is also a module of std and a name anyone may give: refused where it can be the macro.
                "option_env" => return Some((format!("{w}!"), ENVIRONMENT)),
                "env" if self.macros || (in_use && is(i + 1, "as")) => {
                    return Some((format!("{w}!"), ENVIRONMENT))
                }
                "mod" => {
                    let name = i + 1 + usize::from(is(i + 1, "$"));
                    let named = t.get(name).is_some_and(|n| n.word().is_some());
                    // `mod x;` of a source is said by `file_modules` (source_mod_undeclared).
                    let own = named && name == i + 1 && is(name + 1, ";");
                    if own && included {
                        return Some(("mod".into(), OWN_MODULE));
                    }
                    if !own && !(named && is(name + 1, "{")) {
                        return Some(("mod".into(), MACRO_MODULE));
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The file `path` that the macro `name` of `file` reads.
    fn read(&mut self, name: &str, path: &str, file: &Path) -> Option<Refusal> {
        let what = format!("{name}!({path:?})");
        if let Some(why) = shape_error(path) {
            return Some((what, why));
        }
        let from = file.parent().unwrap_or(Path::new("."));
        match self.reach.at(&from.join(path)) {
            Err(why) => Some((what, why)),
            Ok(Some(real)) if name == "include" => {
                let text = std::fs::read_to_string(&real).ok()?;
                self.file(&text, &real, true)
            }
            // A text, a file that is not there (the compiler says it).
            Ok(_) => None,
        }
    }
}

/// The `mod x;` a source declares (a module in a file of its own, which the project does not list).
pub fn file_modules(text: &str) -> Vec<String> {
    let t = tokens(text);
    t.windows(3)
        .filter(|w| w[0].is("mod") && w[2].is(";"))
        .filter_map(|w| w[1].word().map(String::from))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_and_characters_are_read_as_the_language_does() {
        let text = |s: &str| Token::Text(Some(s.into()));
        assert_eq!(
            tokens(
                r###"'"' "a\x2e\u{2e}\"b" r#"c"d"# r"\" b"x" b'"' '\'' &'a r#mod /* " /* */ */ // "
            "last""###
            ),
            [
                text("a..\"b"),
                text("c\"d"),
                text("\\"),
                Token::Text(None),
                Token::Sign('&'),
                Token::Word("a".into()),
                Token::Word("mod".into()),
                text("last"),
            ]
        );
        // Cut short: no panic.
        for s in [
            "\"", "\"\\", "\"\\x", "\"\\u{", "r#\"a", "'", "'\\", "/*", "b", "r#",
        ] {
            tokens(s);
        }
    }
}
