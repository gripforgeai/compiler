//! A text of a project (an id, a name, a version, a path) written in a generated file: the one place where it becomes
//! Rust or TOML. A project may come from anyone, and the tolerant reading keeps a name that is not valid: written as it
//! is, a line end or a quote in it would add code or a dependency to the game. Valid names come out unchanged.
//! (The JSON files are written by serde_json, which does the same.)

/// In a comment, of Rust or TOML: it stays on its line, and says what is there.
pub fn comment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        // The marks that turn the direction of a line round would show another text than the one read.
        let turns = matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        if c.is_control() || turns || matches!(c, '\u{2028}' | '\u{2029}') {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// A Rust string, its quotes included.
pub fn rust_string(text: &str) -> String {
    format!("{text:?}")
}

/// A TOML string, its quotes included (its escapes are the ones of JSON, and DEL).
pub fn toml_string(text: &str) -> String {
    serde_json::Value::String(text.into())
        .to_string()
        .replace('\u{7f}', "\\u007F")
}

/// A part of a name that Rust or cargo reads as a word (a module, a crate): letters, digits, `_` and `-`, any other
/// sign as `other`.
pub fn word(text: &str, other: char) -> String {
    text.chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' || c == '-' => c,
            _ => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_valid_is_unchanged_and_the_rest_stays_in_its_place() {
        assert_eq!(comment("Hall/Porte é"), "Hall/Porte é");
        assert_eq!(comment("a\nb\r\u{202e}"), "a\\u{a}b\\u{d}\\u{202e}");
        assert_eq!(rust_string("a\"\n\u{7}"), "\"a\\\"\\n\\u{7}\"");
        assert_eq!(toml_string("a\"\n\u{7f}"), "\"a\\\"\\n\\u007F\"");
        assert_eq!(word("game_a-1", '-'), "game_a-1");
        assert_eq!(word("a\"\n[x]", '-'), "a---x-");
    }
}
