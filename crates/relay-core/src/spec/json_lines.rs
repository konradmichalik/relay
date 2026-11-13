//! Lines of object keys in JSON text. `serde_json` keeps no positions, so this
//! second, allocation-light pass over text `serde_json` has already accepted
//! records where the shallow keys sit. Minified specs put everything on line 1,
//! so columns are counted incrementally instead of per key.

use super::source::KeyLines;
use crate::json_pointer::push_segment;

struct Frame {
    object: bool,
    expecting_key: bool,
    index: usize,
    /// The current key of an object, only kept where pointers are still recorded.
    key: Option<String>,
}

pub(crate) fn key_lines(text: &str, max_depth: usize) -> KeyLines {
    let bytes = text.as_bytes();
    let mut lines = KeyLines::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut line = 1;
    let mut column = 1;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'\n' => {
                line += 1;
                column = 0;
            }
            b'"' => {
                let start = i;
                let start_column = column;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                        column += 1;
                    }
                    if i < bytes.len() && !is_continuation(bytes[i]) {
                        column += 1;
                    }
                    i += 1;
                }
                column += 1;
                let depth = stack.len();
                if let Some(frame) = stack.last_mut()
                    && frame.object
                    && frame.expecting_key
                {
                    frame.expecting_key = false;
                    if depth <= max_depth {
                        let key = decode(&text[start..=i.min(bytes.len() - 1)]);
                        let mut pointer = parent_pointer(&stack[..depth - 1]);
                        push_segment(&mut pointer, &key);
                        lines.insert(pointer, (line, start_column));
                        if let Some(frame) = stack.last_mut() {
                            frame.key = Some(key);
                        }
                    }
                }
            }
            b'{' | b'[' => stack.push(Frame {
                object: b == b'{',
                expecting_key: b == b'{',
                index: 0,
                key: None,
            }),
            b'}' | b']' => {
                stack.pop();
            }
            b',' => {
                if let Some(frame) = stack.last_mut() {
                    if frame.object {
                        frame.expecting_key = true;
                    } else {
                        frame.index += 1;
                    }
                }
            }
            _ => {}
        }
        if !is_continuation(b) {
            column += 1;
        }
        i += 1;
    }
    lines
}

fn is_continuation(b: u8) -> bool {
    b & 0xC0 == 0x80
}

fn parent_pointer(frames: &[Frame]) -> String {
    let mut pointer = String::new();
    for frame in frames {
        if frame.object {
            push_segment(&mut pointer, frame.key.as_deref().unwrap_or_default());
        } else {
            push_segment(&mut pointer, &frame.index.to_string());
        }
    }
    pointer
}

/// The quoted key, escapes resolved; `serde_json` already accepted the text.
fn decode(quoted: &str) -> String {
    if quoted.contains('\\') {
        serde_json::from_str(quoted).unwrap_or_default()
    } else {
        quoted.trim_matches('"').to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_shallow_keys_with_lines_and_columns() {
        let text = "{\n  \"paths\": {\n    \"/a/{id}\": {\n      \"get\": {\"x\": [1, {\"deep\": 2}]}\n    }\n  },\n  \"t\\u0041g\": 1\n}";
        let lines = key_lines(text, 3);
        assert_eq!(lines.get("/paths"), Some(&(2, 3)));
        assert_eq!(lines.get("/paths/~1a~1{id}"), Some(&(3, 5)));
        assert_eq!(lines.get("/paths/~1a~1{id}/get"), Some(&(4, 7)));
        assert_eq!(lines.get("/tAg"), Some(&(7, 3)));
        assert!(
            !lines.contains_key("/paths/~1a~1{id}/get/x"),
            "depth 4 is not recorded"
        );
    }

    #[test]
    fn array_indices_and_columns_on_one_line() {
        let text = r#"{"a":[{"b":1},{"ü":2,"c":3}]}"#;
        let lines = key_lines(text, 5);
        assert_eq!(lines.get("/a/0/b"), Some(&(1, 8)));
        assert_eq!(lines.get("/a/1/c"), Some(&(1, 22)));
    }

    #[test]
    fn strings_with_quotes_and_braces_do_not_confuse_the_stack() {
        let text = r#"{"a": "x\"{[", "b": {"c": 1}}"#;
        let lines = key_lines(text, 5);
        assert_eq!(lines.get("/b/c"), Some(&(1, 22)));
    }
}
