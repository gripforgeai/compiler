//! What a file of the game's Rust makes the compiler read: `include!`, `include_str!`, `include_bytes!`, a module in a
//! file of its own, the assembler. The game is compiled after this build, on the same machine: a path there reads the
//! disk as a path of project.gripforge does, so it keeps the same rule (crate::reach). `env!` and `option_env!` write a
//! variable of that machine into the game: only those cargo makes from the package (`CARGO_PKG_...`) are let through.
//!
//! This reads the text before anything is compiled, to say early what is wrong and where. It is not the barrier: a
//! macro can write a name this does not see. The barrier is what rustc says it read, checked after the compilation
//! (crate::compiled); the assembler alone, which rustc does not list, is judged on the text ([`assembler`]).

use crate::reach::{shape_error, Reach};
use ra_ap_rustc_lexer::{
    is_id_start, strip_shebang, tokenize, FrontmatterAllowed, LiteralKind, TokenKind,
};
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

/// The raw tokens of Rust source, as rustc has them in edition 2021: where each starts, its kind, its text.
fn split(text: &str) -> impl Iterator<Item = (usize, TokenKind, &str)> {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut at = start + strip_shebang(&text[start..]).unwrap_or(0);
    std::iter::from_fn(move || {
        let t = tokenize(&text[at..], FrontmatterAllowed::No).next()?;
        // `#"` or `##`: the lexer has them for the strings of edition 2024. A game is in edition 2021, where rustc goes
        // back to after the first `#`, a sign like the others; so here, or the string that follows is cut in two.
        let (kind, len) = match t.kind {
            TokenKind::GuardedStrPrefix => (TokenKind::Pound, 1),
            kind => (kind, t.len as usize),
        };
        let from = at;
        at += len;
        Some((from, kind, &text[from..at]))
    })
}

/// The tokens of Rust source, split by the lexer of rustc itself: comments, characters and lifetimes left out.
pub fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    for (_, kind, s) in split(text) {
        out.push(match kind {
            TokenKind::Whitespace
            | TokenKind::LineComment { .. }
            | TokenKind::BlockComment { .. }
            | TokenKind::Lifetime { .. }
            | TokenKind::RawLifetime => continue,
            TokenKind::RawIdent => Token::Word(s[2..].into()),
            TokenKind::Literal { kind, suffix_start } => {
                let s = &s[..suffix_start as usize];
                match kind {
                    LiteralKind::Char { .. } | LiteralKind::Byte { .. } => continue,
                    LiteralKind::Int { .. } | LiteralKind::Float { .. } => Token::Word(s.into()),
                    LiteralKind::Str { terminated: true } => {
                        Token::Text(quoted(&s[1..s.len() - 1]))
                    }
                    LiteralKind::RawStr {
                        n_hashes: Some(n), ..
                    } => {
                        let edge = n as usize + 1;
                        Token::Text(Some(s[1 + edge..s.len() - edge].into()))
                    }
                    _ => Token::Text(None),
                }
            }
            _ if s.starts_with(is_id_start) => Token::Word(s.into()),
            _ => {
                out.extend(s.chars().map(Token::Sign));
                continue;
            }
        });
    }
    out
}

/// The line of the first thing rustc calls malformed: a string or a comment left open, a character that is not one, a name
/// glued to what follows it. rustc says it and may still read the files the rest names: it is refused, not imitated.
pub fn malformed(text: &str) -> Option<usize> {
    let bad = split(text).find(|(_, kind, s)| match *kind {
        TokenKind::BlockComment { terminated, .. } => !terminated,
        TokenKind::Lifetime { starts_with_number } => starts_with_number,
        TokenKind::Literal { kind, suffix_start } => match kind {
            LiteralKind::Char { terminated } | LiteralKind::Byte { terminated } => {
                !(terminated && one_character(&s[..suffix_start as usize]))
            }
            LiteralKind::Str { terminated }
            | LiteralKind::ByteStr { terminated }
            | LiteralKind::CStr { terminated } => !terminated,
            LiteralKind::RawStr { n_hashes }
            | LiteralKind::RawByteStr { n_hashes }
            | LiteralKind::RawCStr { n_hashes } => n_hashes.is_none(),
            LiteralKind::Int { .. } | LiteralKind::Float { .. } => false,
        },
        TokenKind::UnknownPrefix
        | TokenKind::UnknownPrefixLifetime
        | TokenKind::InvalidIdent
        | TokenKind::Unknown => true,
        _ => false,
    })?;
    Some(text[..bad.0].matches('\n').count() + 1)
}

/// Whether a character literal (`'a'`, `b'\n'`, its quotes included) holds one character.
fn one_character(s: &str) -> bool {
    let inside = &s[s.find('\'').map_or(0, |q| q + 1)..s.len() - 1];
    if inside.starts_with('\\') {
        // A byte goes to \xff, a character to \x7f.
        return match inside.strip_prefix("\\x").filter(|_| s.starts_with('b')) {
            Some(code) => code.len() == 2 && hex(code).is_some(),
            None => quoted(inside).is_some_and(|c| c.chars().count() == 1),
        };
    }
    inside.chars().count() == 1 && !matches!(inside, "\n" | "\r" | "\t" | "'")
}

/// A number in hexadecimal, digits only.
fn hex(code: &str) -> Option<u32> {
    let digits = code.bytes().all(|b| b.is_ascii_hexdigit());
    u32::from_str_radix(code, 16).ok().filter(|_| digits)
}

/// The value of a string, from what is between its quotes.
fn quoted(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut c = text.chars();
    while let Some(x) = c.next() {
        if x != '\\' {
            out.push(x);
            continue;
        }
        out.push(match c.next()? {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            '0' => '\0',
            k @ ('\\' | '"' | '\'') => k,
            '\n' => {
                let rest = c.as_str().trim_start_matches([' ', '\t', '\n', '\r']);
                c = rest.chars();
                continue;
            }
            'x' => {
                let code: String = c.by_ref().take(2).collect();
                let code = hex(&code).filter(|_| code.len() == 2)?;
                u8::try_from(code).ok().filter(u8::is_ascii)?.into()
            }
            'u' => {
                let code: String = c.by_ref().take_while(|x| *x != '}').collect();
                char::from_u32(hex(&code.strip_prefix('{')?.replace('_', ""))?)?
            }
            _ => return None,
        });
    }
    Some(out)
}

/// Why the Rust of the game is refused: `(what it writes, why)`.
pub type Refusal = (String, &'static str);

const UNREAD: &str =
    "reads a file whose path is not written there as one plain string, so nobody can say which";
const RENAMED: &str =
    "is given another name or handed to a macro, so nobody can say which file it reads";
const CLIMBS: &str =
    "climbs with `..`: the code names a file beside it or below, whatever a link on the way leads to";
/// Why a text rustc cannot split is refused (`source_malformed`).
pub const MALFORMED: &str =
    "holds a text, a character or a comment that is malformed or left open, or a name glued to what follows it: what comes after it cannot be read";
const ASSEMBLER: &str = "gives text to the assembler, which can read any file (.incbin)";
const MACRO_MODULE: &str = "is a module a macro writes, so nobody can say which file it reads";
const OWN_MODULE: &str =
    "holds a module in a file of its own: every file of the game's code is declared in sources";

/// Why a variable of the machine is refused (`source_environment`).
pub const ENVIRONMENT: &str = "would write a variable of the machine that compiles into the game";
/// The variables cargo makes from the Cargo.toml this build writes.
pub const PACKAGE: &str = "CARGO_PKG_";

/// The first of the files (their texts) that calls the assembler, and by which name: rustc does not list what the
/// assembler reads, so this is refused on the text. `asm` is a plain name unless it can be the macro.
pub fn assembler<'a>(texts: impl Iterator<Item = &'a str>) -> Option<(usize, &'static str)> {
    let all: Vec<Vec<Token>> = texts.map(tokens).collect();
    let macros = all.iter().flatten().any(|t| t.is("macro_rules"));
    all.iter().enumerate().find_map(|(n, t)| {
        let mut in_use = false;
        (0..t.len()).find_map(|i| {
            in_use = t[i].is("use") || (in_use && !t[i].is(";"));
            let called = t.get(i + 1).is_some_and(|x| x.is("!"));
            match t[i].word()? {
                "global_asm" => Some((n, "global_asm")),
                "naked_asm" => Some((n, "naked_asm")),
                "asm" if called || in_use || macros => Some((n, "asm")),
                _ => None,
            }
        })
    })
}

/// The first thing the files of the game's Rust (each its real place and its text) make the compiler read out of
/// `reach`, through the files they include too: which file, and why. A quick word to who writes the game, before the
/// compilation: a macro can hide a name from it. What rustc did read is judged after (crate::compiled).
pub fn first_out(files: &[(PathBuf, String)], reach: &Reach) -> Option<(usize, Refusal)> {
    let bad = |(i, (_, t)): (usize, &(PathBuf, String))| Some((i, malformed(t)?));
    if let Some((i, line)) = files.iter().enumerate().find_map(bad) {
        return Some((i, (format!("line {line}"), MALFORMED)));
    }
    if let Some((i, w)) = assembler(files.iter().map(|(_, t)| t.as_str())) {
        return Some((i, (w.into(), ASSEMBLER)));
    }
    let mut w = Walk {
        reach,
        seen: BTreeSet::new(),
    };
    (0..files.len()).find_map(|i| w.file(&files[i].1, &files[i].0, false).map(|r| (i, r)))
}

struct Walk<'a> {
    reach: &'a Reach,
    seen: BTreeSet<PathBuf>,
}

impl Walk<'_> {
    fn file(&mut self, text: &str, file: &Path, included: bool) -> Option<Refusal> {
        if !self.seen.insert(file.to_path_buf()) {
            return None;
        }
        let t = tokens(text);
        let is = |i: usize, s: &str| t.get(i).is_some_and(|x| x.is(s));
        let open = |i: usize| is(i, "(") || is(i, "[") || is(i, "{");
        let close = |i: usize| is(i, ")") || is(i, "]") || is(i, "}");
        for i in 0..t.len() {
            let Some(w) = t[i].word() else { continue };
            // `include` and `env` are names anyone may give: they are the macros where they are called.
            let called = is(i + 1, "!") && open(i + 2);
            match w {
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
                "env" | "option_env" if called => match t.get(i + 3) {
                    Some(Token::Text(Some(v))) if v.starts_with(PACKAGE) => {}
                    Some(Token::Text(Some(v))) => {
                        return Some((format!("{w}!({v:?})"), ENVIRONMENT))
                    }
                    _ => return Some((format!("{w}!"), ENVIRONMENT)),
                },
                "option_env" => return Some((format!("{w}!"), ENVIRONMENT)),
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
        if path.split('/').any(|p| p == "..") {
            return Some((what, CLIMBS));
        }
        let from = file.parent().unwrap_or(Path::new("."));
        match self.reach.at(&from.join(path)) {
            Err(why) => Some((what, why)),
            Ok(Some(real)) if name == "include" => {
                let text = std::fs::read_to_string(&real).ok()?;
                if let Some(line) = malformed(&text) {
                    return Some((format!("{path}, line {line}"), MALFORMED));
                }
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
                Token::Word("mod".into()),
                text("last"),
            ]
        );
        // A name glued to a literal is its suffix, whatever the literal: the `#` after it is a sign, the string is whole.
        for before in [
            "\"\"r",
            "\"\"b",
            "b\"\"r",
            "c\"\"r",
            "r\"\"r",
            "br#\"\"#r",
            "cr\"\"r",
            "'a'r",
            "b'a'r",
            "1r",
            "1.0r",
            "1",
            "z",
            "'b",
            "'a ",
            "",
        ] {
            for signs in 1..4 {
                let t = tokens(&format!("{before}{}\"x\" last", "#".repeat(signs)));
                let mut end = vec![Token::Sign('#'); signs];
                end.extend([text("x"), Token::Word("last".into())]);
                assert!(t.ends_with(&end), "{before} {signs}: {t:?}");
            }
        }
        // What starts nothing: a first line `#!`, the blanks of the language.
        let last = [Token::Word("last".into())];
        for first in ["#!/bin/x \"", "#!/*!", "#! '"] {
            assert_eq!(tokens(&format!("{first}\nlast")), last, "{first}");
        }
        assert_eq!(tokens("\u{85}\u{200e}last\u{200f}"), last);
        let attribute = tokens("#!\u{200e}[allow(unused)] last");
        assert_eq!(attribute[0], Token::Sign('#'));
        assert!(attribute.ends_with(&last));
        // Cut short: no panic.
        for s in [
            "\"", "\"\\", "\"\\x", "\"\\u{", "r#\"a", "'", "'\\", "/*", "b", "r#",
        ] {
            tokens(s);
        }
    }

    #[test]
    fn a_text_rustc_calls_malformed_is_said_with_its_line() {
        for bad in [
            "'ab'",
            "b'ab'",
            "''",
            "'\\q'",
            "'\\x4'",
            "'\\u{110000}'",
            "'\n'",
            "'\"",
            "'\\",
            "\"",
            "\"\\\"",
            "b\"",
            "c\"",
            "r\"",
            "r#\"a\"",
            "br#\"",
            "cr##\"\"#",
            "/*",
            "/* /* */",
            "z\"x\"",
            "z'x'",
            "z#x",
            "'a#x",
            "'1a ",
            "\u{201c}x",
        ] {
            assert_eq!(
                malformed(&format!("fn a() {{}}\n\n{bad}")),
                Some(3),
                "{bad:?}"
            );
        }
        for good in [
            "'a'",
            "'\"'",
            "'\\''",
            "'\\\\'",
            "'\\x7f'",
            "b'\\xff'",
            "'\\u{1_F600}'",
            "'\u{1F600}'",
            "'\\n' b'\\0'",
            "&'a str",
            "'static",
            "'r#a ",
            "\"\"r#\"x\"",
            "r#\"\"\"# br\"\\\" c\"a\" cr\"\"",
            "/* /* \" */ ' */",
            "// ' \"",
            "#!/bin/x \"",
            "r#mod 1..2 1.0e3f32 0xff_u8",
            "\u{feff}\u{85}\u{200e}x",
            "\"a\\\r\n b\"",
        ] {
            assert_eq!(malformed(good), None, "{good:?}");
        }
    }
}
