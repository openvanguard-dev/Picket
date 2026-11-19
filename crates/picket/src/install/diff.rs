//! A small unified-style line diff for showing settings changes before they are applied.

/// Lines of context shown around each change.
const CONTEXT: usize = 3;

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Same,
    Del,
    Add,
}

/// Renders a unified-style diff of `old` → `new` with `---`/`+++` headers.
/// Returns an empty string when the texts are equal.
pub fn unified(old: &str, new: &str, old_label: &str, new_label: &str) -> String {
    if old == new {
        return String::new();
    }
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let ops = line_ops(&a, &b);

    // Pair each op with the line it refers to.
    let (mut i, mut j) = (0, 0);
    let mut lines: Vec<(Op, &str)> = Vec::with_capacity(ops.len());
    for op in ops {
        match op {
            Op::Same => {
                lines.push((op, a[i]));
                i += 1;
                j += 1;
            }
            Op::Del => {
                lines.push((op, a[i]));
                i += 1;
            }
            Op::Add => {
                lines.push((op, b[j]));
                j += 1;
            }
        }
    }

    // Keep only lines within CONTEXT of a change.
    let n = lines.len();
    let mut keep = vec![false; n];
    for (idx, (op, _)) in lines.iter().enumerate() {
        if *op != Op::Same {
            let lo = idx.saturating_sub(CONTEXT);
            let hi = (idx + CONTEXT + 1).min(n);
            keep[lo..hi].iter_mut().for_each(|k| *k = true);
        }
    }

    let mut out = format!("--- {old_label}\n+++ {new_label}\n");
    let mut in_hunk = false;
    for (idx, (op, line)) in lines.iter().enumerate() {
        if !keep[idx] {
            in_hunk = false;
            continue;
        }
        if !in_hunk {
            out.push_str("@@\n");
            in_hunk = true;
        }
        let prefix = match op {
            Op::Same => ' ',
            Op::Del => '-',
            Op::Add => '+',
        };
        out.push(prefix);
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Computes an edit script by longest common subsequence. Settings files are small;
/// for very large inputs it falls back to "delete all, add all".
fn line_ops(a: &[&str], b: &[&str]) -> Vec<Op> {
    let (n, m) = (a.len(), b.len());
    if n.saturating_mul(m) > 16_000_000 {
        let mut ops = vec![Op::Del; n];
        ops.extend(std::iter::repeat_n(Op::Add, m));
        return ops;
    }
    // lcs[i][j] = LCS length of a[i..] and b[j..].
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::with_capacity(n + m);
    while i < n && j < m {
        if a[i] == b[j] {
            ops.push(Op::Same);
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            ops.push(Op::Del);
            i += 1;
        } else {
            ops.push(Op::Add);
            j += 1;
        }
    }
    ops.extend(std::iter::repeat_n(Op::Del, n - i));
    ops.extend(std::iter::repeat_n(Op::Add, m - j));
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_texts_produce_nothing() {
        assert_eq!(unified("a\nb\n", "a\nb\n", "x", "y"), "");
    }

    #[test]
    fn shows_additions_and_deletions_with_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        let d = unified(old, new, "old", "new");
        assert_eq!(
            d,
            "--- old\n+++ new\n@@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n"
        );
    }
}
