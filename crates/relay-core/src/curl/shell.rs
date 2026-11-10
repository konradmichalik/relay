use std::fmt::Write as _;
use std::iter::Peekable;
use std::str::Chars;

use super::CurlError;

/// Splits a command into words like a POSIX shell, without expansion:
/// `'…'` is literal, `"…"` keeps `\"`, `\\`, `\$` and `` \` `` escapes,
/// `$'…'` takes ANSI-C escapes, and a backslash before a line break joins lines.
pub fn split_words(command: &str) -> Result<Vec<String>, CurlError> {
    let mut words = Vec::new();
    let mut word: Option<Vec<u8>> = None;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            if let Some(done) = word.take() {
                words.push(String::from_utf8_lossy(&done).into_owned());
            }
            continue;
        }
        if c == '\\' && matches!(chars.peek(), Some('\n' | '\r')) {
            skip_line_break(&mut chars);
            continue;
        }
        let current = word.get_or_insert_with(Vec::new);
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    push_char(current, next);
                }
            }
            '\'' => single_quoted(&mut chars, current)?,
            '"' => double_quoted(&mut chars, current)?,
            '$' if chars.peek() == Some(&'\'') => {
                chars.next();
                ansi_c_quoted(&mut chars, current)?;
            }
            _ => push_char(current, c),
        }
    }
    if let Some(done) = word {
        words.push(String::from_utf8_lossy(&done).into_owned());
    }
    Ok(words)
}

fn skip_line_break(chars: &mut Peekable<Chars<'_>>) {
    if chars.next() == Some('\r') && chars.peek() == Some(&'\n') {
        chars.next();
    }
}

fn push_char(word: &mut Vec<u8>, c: char) {
    let mut buf = [0; 4];
    word.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

fn single_quoted(chars: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>) -> Result<(), CurlError> {
    loop {
        match chars.next() {
            Some('\'') => return Ok(()),
            Some(c) => push_char(word, c),
            None => return Err(CurlError::UnterminatedQuote),
        }
    }
}

fn double_quoted(chars: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>) -> Result<(), CurlError> {
    loop {
        match chars.next() {
            Some('"') => return Ok(()),
            Some('\\') => match chars.next() {
                Some(c @ ('"' | '\\' | '$' | '`')) => push_char(word, c),
                Some('\n') => {}
                Some(c) => {
                    word.push(b'\\');
                    push_char(word, c);
                }
                None => return Err(CurlError::UnterminatedQuote),
            },
            Some(c) => push_char(word, c),
            None => return Err(CurlError::UnterminatedQuote),
        }
    }
}

fn ansi_c_quoted(chars: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>) -> Result<(), CurlError> {
    loop {
        match chars.next() {
            Some('\'') => return Ok(()),
            Some('\\') => {
                let escaped = chars.next().ok_or(CurlError::UnterminatedQuote)?;
                ansi_c_escape(chars, word, escaped);
            }
            Some(c) => push_char(word, c),
            None => return Err(CurlError::UnterminatedQuote),
        }
    }
}

fn ansi_c_escape(chars: &mut Peekable<Chars<'_>>, word: &mut Vec<u8>, escaped: char) {
    match escaped {
        'n' => word.push(b'\n'),
        'r' => word.push(b'\r'),
        't' => word.push(b'\t'),
        'x' => {
            let code = hex_digits(chars, 2);
            word.push(u8::try_from(code).unwrap_or(b'?'));
        }
        'u' => push_char(
            word,
            char::from_u32(hex_digits(chars, 4)).unwrap_or(char::REPLACEMENT_CHARACTER),
        ),
        // `\\`, `\'`, `\"` and unknown escapes keep the character.
        other => push_char(word, other),
    }
}

fn hex_digits(chars: &mut Peekable<Chars<'_>>, max: usize) -> u32 {
    let mut value = 0;
    for _ in 0..max {
        match chars.peek().and_then(|c| c.to_digit(16)) {
            Some(digit) => {
                value = value * 16 + digit;
                chars.next();
            }
            None => break,
        }
    }
    value
}

/// Single-quoted for any POSIX shell; an embedded `'` becomes `'\''`.
pub(super) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Like [`quote`] for UTF-8, else ANSI-C quoted (`$'\xff'`), which bash and zsh understand.
pub(super) fn quote_bytes(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return quote(text);
    }
    let mut quoted = String::from("$'");
    for &byte in bytes {
        match byte {
            b'\\' => quoted.push_str(r"\\"),
            b'\'' => quoted.push_str(r"\'"),
            b'\n' => quoted.push_str(r"\n"),
            b'\r' => quoted.push_str(r"\r"),
            b'\t' => quoted.push_str(r"\t"),
            0x20..=0x7e => quoted.push(char::from(byte)),
            _ => {
                let _ = write!(quoted, "\\x{byte:02x}");
            }
        }
    }
    quoted.push('\'');
    quoted
}
