//! JSON pointer segments (RFC 6901), shared by the spec index, schema checks and the JSON diff.

/// Appends `/segment` with `~` and `/` escaped as `~0` and `~1`.
pub(crate) fn push_segment(pointer: &mut String, segment: &str) {
    pointer.push('/');
    for c in segment.chars() {
        match c {
            '~' => pointer.push_str("~0"),
            '/' => pointer.push_str("~1"),
            c => pointer.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::push_segment;

    #[test]
    fn pointer_segments_are_escaped() {
        let mut pointer = String::new();
        for segment in ["paths", "/a~b/{id}", "get"] {
            push_segment(&mut pointer, segment);
        }
        assert_eq!(pointer, "/paths/~1a~0b~1{id}/get");
    }
}
