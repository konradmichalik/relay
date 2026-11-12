use serde::Serialize;

/// Bodies above this many bytes are not compared line by line.
pub const TEXT_LIMIT: usize = 256 * 1024;
/// The line table after the common start and end are cut; bounds memory and time.
const CELL_LIMIT: usize = 4_000_000;
/// Unchanged lines shown around a change.
const CONTEXT: usize = 2;
/// Lines listed over all hunks; the rest is counted in `omitted`.
pub const MAX_LINES: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LineOp {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub op: LineOp,
    pub text: String,
}

/// Changed lines with up to two unchanged lines around them; line numbers start at 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub before_start: usize,
    pub after_start: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct TextDiff {
    pub hunks: Vec<Hunk>,
    pub added: usize,
    pub removed: usize,
    pub omitted: usize,
}

/// A line diff (longest common subsequence); `None` when either text is above
/// [`TEXT_LIMIT`] or the differing middle is too big to compare.
pub(super) fn diff(before: &str, after: &str) -> Option<TextDiff> {
    if before.len() > TEXT_LIMIT || after.len() > TEXT_LIMIT {
        return None;
    }
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let ops = script(&old, &new)?;
    Some(hunks(&ops, &old, &new))
}

/// Edit script as `(op, index in old or new)`.
fn script(old: &[&str], new: &[&str]) -> Option<Vec<(LineOp, usize)>> {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let a = &old[prefix..old.len() - suffix];
    let b = &new[prefix..new.len() - suffix];
    let width = b.len() + 1;
    if (a.len() + 1).saturating_mul(width) > CELL_LIMIT {
        return None;
    }
    // lengths[i * width + j]: longest common subsequence of a[i..] and b[j..].
    let mut lengths = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lengths[i * width + j] = if a[i] == b[j] {
                lengths[(i + 1) * width + j + 1] + 1
            } else {
                lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
            };
        }
    }
    let mut ops: Vec<(LineOp, usize)> = (0..prefix).map(|i| (LineOp::Same, i)).collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            ops.push((LineOp::Same, prefix + i));
            i += 1;
            j += 1;
        } else if i < a.len()
            && (j == b.len() || lengths[(i + 1) * width + j] >= lengths[i * width + j + 1])
        {
            // Removed lines go first on a tie, as in `diff -u`.
            ops.push((LineOp::Removed, prefix + i));
            i += 1;
        } else {
            ops.push((LineOp::Added, prefix + j));
            j += 1;
        }
    }
    ops.extend((old.len() - suffix..old.len()).map(|i| (LineOp::Same, i)));
    Some(ops)
}

fn hunks(ops: &[(LineOp, usize)], old: &[&str], new: &[&str]) -> TextDiff {
    let mut out = TextDiff::default();
    // Old and new line numbers (0-based) before each op.
    let mut positions = Vec::with_capacity(ops.len());
    let (mut o, mut n) = (0, 0);
    for (op, _) in ops {
        positions.push((o, n));
        match op {
            LineOp::Same => {
                o += 1;
                n += 1;
            }
            LineOp::Removed => o += 1,
            LineOp::Added => n += 1,
        }
    }
    let changed: Vec<usize> = (0..ops.len())
        .filter(|&k| ops[k].0 != LineOp::Same)
        .collect();
    let mut listed = 0;
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(CONTEXT);
        let mut end = changed[k];
        while k + 1 < changed.len() && changed[k + 1] <= end + 2 * CONTEXT + 1 {
            k += 1;
            end = changed[k];
        }
        let end = (end + CONTEXT).min(ops.len() - 1);
        let mut lines = Vec::new();
        for (op, index) in &ops[start..=end] {
            match op {
                LineOp::Added => out.added += 1,
                LineOp::Removed => out.removed += 1,
                LineOp::Same => {}
            }
            if listed == MAX_LINES {
                out.omitted += 1;
                continue;
            }
            listed += 1;
            let text = if *op == LineOp::Added {
                new[*index]
            } else {
                old[*index]
            };
            lines.push(Line {
                op: *op,
                text: text.to_owned(),
            });
        }
        if !lines.is_empty() {
            let (before, after) = positions[start];
            out.hunks.push(Hunk {
                before_start: before + 1,
                after_start: after + 1,
                lines,
            });
        }
        k += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(op: LineOp, text: &str) -> Line {
        Line {
            op,
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_changed_line_shows_with_its_context() {
        let before = "a\nb\nc\nd\ne\nf\ng";
        let after = "a\nb\nc\nD\ne\nf\ng";

        let diff = diff(before, after).expect("compared");

        assert_eq!(
            diff.hunks,
            [Hunk {
                before_start: 2,
                after_start: 2,
                lines: vec![
                    line(LineOp::Same, "b"),
                    line(LineOp::Same, "c"),
                    line(LineOp::Removed, "d"),
                    line(LineOp::Added, "D"),
                    line(LineOp::Same, "e"),
                    line(LineOp::Same, "f"),
                ],
            }]
        );
        assert_eq!((diff.added, diff.removed), (1, 1));
    }

    #[test]
    fn distant_changes_make_separate_hunks() {
        let before: Vec<String> = (0..20).map(|n| n.to_string()).collect();
        let mut after = before.clone();
        after[1] = "x".to_owned();
        after.push("tail".to_owned());

        let diff = diff(&before.join("\n"), &after.join("\n")).expect("compared");

        assert_eq!(diff.hunks.len(), 2);
        assert_eq!(diff.hunks[1].after_start, 19);
        assert_eq!(
            diff.hunks[1].lines.last(),
            Some(&line(LineOp::Added, "tail"))
        );
        assert_eq!((diff.added, diff.removed), (2, 1));
    }

    #[test]
    fn equal_text_has_no_hunks() {
        assert_eq!(diff("a\nb", "a\nb"), Some(TextDiff::default()));
    }

    #[test]
    fn text_above_the_limit_is_not_compared() {
        let big = "x\n".repeat(TEXT_LIMIT);

        assert_eq!(diff(&big, "x"), None);
    }

    #[test]
    fn lines_beyond_the_cap_are_counted() {
        let after = "y\n".repeat(MAX_LINES + 3);

        let diff = diff("", &after).expect("compared");

        assert_eq!(diff.added, MAX_LINES + 3);
        assert_eq!(diff.omitted, 3);
    }
}
