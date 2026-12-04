//! Following a file's errors from one edit to the next, for `cairn mcp` (decision 0038), so
//! that `check` can say when the edits an agent makes at an error aren't fixing it.
//!
//! An error is its code and its place. Its message isn't part of it: an agent trying one
//! member name after another gets a new message each time, and is still stuck on the same
//! error. Its place moves when lines above it are added or removed, so each check diffs the
//! file's lines against the last check's, into the lines that stayed and the hunks that
//! changed, and moves every error it was following with its line.
//!
//! What counts as an attempt at an error:
//! - a hunk that changed the error's own line is an attempt at it, and at no other error;
//! - a hunk that changed the line of something else the compiler pointed at (another error,
//!   a warning such as a `todo()` being filled in) is aimed at that, and at nothing near it;
//! - a hunk that changed lines nothing was pointed at (a comment above the error, a
//!   declaration nearby) is an attempt at every error within `NEAR` lines of it;
//! - lines only added (new code being written) are an attempt at an error only when they
//!   land right next to it.
//!
//! So an agent working through a file's errors one by one hasn't tried the ones it hasn't
//! reached, even on the next line, edits in several places before one check count only
//! where they were made, and filling in holes or writing on below an error isn't trying to
//! fix it. Lines are compared without their indentation, so re-indenting is no attempt. An
//! error a syntax error hides is kept, not forgotten, until the file parses again.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

/// How many attempts an error survives before it's stuck.
pub const STUCK_AFTER: u32 = 3;
/// How close a hunk that changed no error's line has to come to an error, in lines, to count
/// as an attempt at it.
pub const NEAR: usize = 3;
/// Files with more lines than this aren't followed: a line's hash is kept for each line.
pub const LINES_MOST: usize = 50_000;
/// The most errors followed in one file, those a syntax error hides included.
const FOLLOWED_MOST: usize = 400;
/// How deep the diff looks for unchanged lines inside a changed stretch before calling the
/// rest of it changed.
const DIFF_DEPTH_MOST: usize = 32;

/// The codes of syntax errors that stop the parser reading part of a file, so that what the
/// checker would have said about that part is missing. Other errors in the `C01xx` range
/// (`null`, `new`, a cast) are read past, and hide nothing.
const HIDING: &[&str] = &[
    "C0101", "C0102", "C0103", "C0104", "C0105", "C0106", "C0110", "C0116", "C0119",
];

/// Does an error with this code hide others?
pub fn hides_others(code: &str) -> bool {
    HIDING.contains(&code)
}

/// An error as `check` reports it: its code, and the line it starts on (from 1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    pub code: &'static str,
    pub line: usize,
}

/// One error being followed.
#[derive(Clone, Debug)]
struct Followed {
    code: &'static str,
    /// The line it was last on, from 0.
    line: usize,
    /// How many attempts at it it has survived.
    attempts: u32,
    /// In the last check's errors. `false`: hidden by a syntax error, and kept.
    shown: bool,
}

/// What `check` last saw of a file.
#[derive(Clone, Debug)]
pub struct Tally {
    text: u64,
    lines: Vec<u64>,
    errors: Vec<Followed>,
    /// The lines (from 0) of the compiler's other messages, warnings included: a hunk that
    /// changes one of them is aimed at it.
    marked: Vec<usize>,
}

fn hash<T: Hash + ?Sized>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// A hash of each line without its indentation, or `None` for a file too long to follow.
fn line_hashes(text: &str) -> Option<Vec<u64>> {
    let mut out = Vec::new();
    for line in text.lines() {
        if out.len() == LINES_MOST {
            return None;
        }
        out.push(hash(line.trim()));
    }
    Some(out)
}

/// Lines from 1, as `check` gives them, to lines from 0.
fn from_zero(lines: &[usize]) -> Vec<usize> {
    lines.iter().map(|l| l.saturating_sub(1)).collect()
}

/// What changed between two versions of a file, by whole lines.
struct Diff {
    /// For each old line, the new line it is, if it didn't change.
    old_to_new: Vec<Option<usize>>,
    /// For each new line, whether it is an old line unchanged.
    new_kept: Vec<bool>,
    /// The changed stretches, each as its old lines and its new lines. Either may be empty:
    /// lines added, or lines removed (the new range is then where they were).
    hunks: Vec<(Range<usize>, Range<usize>)>,
}

/// Pairs of lines (old, new) that are the same line unchanged, in order. The lines both
/// stretches begin and end with are kept; in between, a line that appears exactly once on
/// each side is a fixed point (the longest run of them in order is kept, as in a patience
/// diff), and the stretches between fixed points are looked at the same way.
fn unchanged(
    old: &[u64],
    new: &[u64],
    mut o: Range<usize>,
    mut n: Range<usize>,
    depth: usize,
    out: &mut Vec<(usize, usize)>,
) {
    while o.start < o.end && n.start < n.end && old[o.start] == new[n.start] {
        out.push((o.start, n.start));
        o.start += 1;
        n.start += 1;
    }
    let mut tail = Vec::new();
    while o.start < o.end && n.start < n.end && old[o.end - 1] == new[n.end - 1] {
        o.end -= 1;
        n.end -= 1;
        tail.push((o.end, n.end));
    }
    if o.start < o.end && n.start < n.end && depth < DIFF_DEPTH_MOST {
        // (times in old, where in old, times in new, where in new)
        let mut seen: HashMap<u64, (u32, usize, u32, usize)> = HashMap::new();
        for i in o.clone() {
            let e = seen.entry(old[i]).or_insert((0, i, 0, 0));
            e.0 += 1;
            e.1 = i;
        }
        for j in n.clone() {
            if let Some(e) = seen.get_mut(&new[j]) {
                e.2 += 1;
                e.3 = j;
            }
        }
        let mut pairs: Vec<(usize, usize)> = seen
            .values()
            .filter(|e| e.0 == 1 && e.2 == 1)
            .map(|e| (e.1, e.3))
            .collect();
        pairs.sort_unstable();
        let fixed = increasing_run(&pairs);
        let (mut po, mut pn) = (o.start, n.start);
        for (fo, fn_) in fixed {
            unchanged(old, new, po..fo, pn..fn_, depth + 1, out);
            out.push((fo, fn_));
            po = fo + 1;
            pn = fn_ + 1;
        }
        unchanged(old, new, po..o.end, pn..n.end, depth + 1, out);
    }
    out.extend(tail.into_iter().rev());
}

/// The longest run of `pairs` (sorted by the first) whose second parts also rise.
fn increasing_run(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    // tops[k]: the index in `pairs` ending the best run of length k + 1 found so far.
    let mut tops: Vec<usize> = Vec::new();
    let mut back: Vec<Option<usize>> = vec![None; pairs.len()];
    for (i, &(_, b)) in pairs.iter().enumerate() {
        let k = tops.partition_point(|&t| pairs[t].1 < b);
        back[i] = k.checked_sub(1).map(|p| tops[p]);
        if k == tops.len() {
            tops.push(i);
        } else {
            tops[k] = i;
        }
    }
    let mut run = Vec::new();
    let mut at = tops.last().copied();
    while let Some(i) = at {
        run.push(pairs[i]);
        at = back[i];
    }
    run.reverse();
    run
}

fn diff(old: &[u64], new: &[u64]) -> Diff {
    let mut pairs = Vec::new();
    unchanged(old, new, 0..old.len(), 0..new.len(), 0, &mut pairs);
    let mut old_to_new = vec![None; old.len()];
    let mut new_kept = vec![false; new.len()];
    let mut hunks = Vec::new();
    let (mut po, mut pn) = (0, 0);
    for &(o, n) in pairs.iter().chain(std::iter::once(&(old.len(), new.len()))) {
        if o > po || n > pn {
            hunks.push((po..o, pn..n));
        }
        if o < old.len() {
            old_to_new[o] = Some(n);
            new_kept[n] = true;
        }
        po = o + 1;
        pn = n + 1;
    }
    Diff {
        old_to_new,
        new_kept,
        hunks,
    }
}

/// Where an error is, in the terms of a diff: on a line that didn't change, or at a place in
/// a hunk.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Line(usize),
    Hunk(usize, usize),
}

impl Tally {
    /// The first check of a file: every error new. `others` are the lines (from 1) of the
    /// compiler's other messages. `None` if the file is too long to follow.
    pub fn first(text: &str, errors: &[Seen], others: &[usize]) -> Option<(Tally, Vec<u32>)> {
        let lines = line_hashes(text)?;
        let followed = errors
            .iter()
            .take(FOLLOWED_MOST)
            .map(|e| Followed {
                code: e.code,
                line: e.line.saturating_sub(1),
                attempts: 0,
                shown: true,
            })
            .collect();
        let tally = Tally {
            text: hash(text),
            lines,
            errors: followed,
            marked: from_zero(others),
        };
        Some((tally, vec![0; errors.len()]))
    }

    /// The counts for `errors`, if `text` is what was last checked; otherwise none.
    pub fn peek(&self, text: &str, errors: &[Seen]) -> Vec<u32> {
        if hash(text) != self.text {
            return vec![0; errors.len()];
        }
        let mut used = vec![false; self.errors.len()];
        errors
            .iter()
            .map(|e| {
                let found = self.errors.iter().enumerate().position(|(i, f)| {
                    !used[i] && f.shown && f.code == e.code && f.line + 1 == e.line
                });
                found.map_or(0, |i| {
                    used[i] = true;
                    self.errors[i].attempts
                })
            })
            .collect()
    }

    /// The next check of the file. Checking the same text again changes nothing. Otherwise
    /// each error is matched with the one it was (the same code, on the same line moved
    /// through the diff, or in the same hunk: at most `NEAR` lines from where it was, or the
    /// only one of its code there before and after), and counts one more attempt if a hunk
    /// was an attempt at it (see the module's notes). `others` are the lines (from 1) of the
    /// compiler's other messages. `broken` (the file has an error that hides others) keeps
    /// the errors that have gone. `None` if the file is now too long to follow.
    pub fn next(
        &self,
        text: &str,
        errors: &[Seen],
        others: &[usize],
        broken: bool,
    ) -> Option<(Tally, Vec<u32>)> {
        if hash(text) == self.text {
            return Some((self.clone(), self.peek(text, errors)));
        }
        let lines = line_hashes(text)?;
        let d = diff(&self.lines, &lines);
        let hunk_of_old = |line: usize| d.hunks.iter().position(|(o, _)| o.contains(&line));
        let was: Vec<Option<Place>> = self
            .errors
            .iter()
            .map(|f| {
                // An error past the last line (at the end of the file) stays at the end.
                if f.line >= self.lines.len() {
                    return Some(Place::Line(f.line - self.lines.len() + lines.len()));
                }
                match d.old_to_new[f.line] {
                    Some(n) => Some(Place::Line(n)),
                    None => {
                        hunk_of_old(f.line).map(|h| Place::Hunk(h, f.line - d.hunks[h].0.start))
                    }
                }
            })
            .collect();
        // A hunk that changed an error's line is an attempt at that error alone, and one that
        // changed a warning's line is aimed at the warning.
        let mut aimed = vec![false; d.hunks.len()];
        for p in &was {
            if let Some(Place::Hunk(h, _)) = p {
                aimed[*h] = true;
            }
        }
        for &l in &self.marked {
            if let Some(h) = hunk_of_old(l) {
                aimed[h] = true;
            }
        }
        let near_unaimed = |line: usize| {
            d.hunks.iter().zip(&aimed).any(|((o, n), &aimed)| {
                if aimed {
                    false
                } else if o.is_empty() {
                    // Lines only added: next to the error, above or below it.
                    line + 1 == n.start || line == n.end
                } else {
                    line + NEAR >= n.start && line < n.end.max(n.start + 1) + NEAR
                }
            })
        };
        // Where each new error is, and how many of each code each hunk holds, before and
        // after: the only one of its code in a hunk on both sides is the same error, however
        // far the hunk moved it.
        let now_of = |line: usize| {
            if d.new_kept.get(line).copied().unwrap_or(false) {
                Place::Line(line)
            } else {
                match d.hunks.iter().position(|(_, n)| n.contains(&line)) {
                    Some(h) => Place::Hunk(h, line - d.hunks[h].1.start),
                    None => Place::Line(line),
                }
            }
        };
        let mut in_hunk: HashMap<(usize, &str), (u32, u32)> = HashMap::new();
        for (f, p) in self.errors.iter().zip(&was) {
            if let Some(Place::Hunk(h, _)) = p {
                in_hunk.entry((*h, f.code)).or_default().0 += 1;
            }
        }
        for e in errors {
            if let Place::Hunk(h, _) = now_of(e.line.saturating_sub(1)) {
                in_hunk.entry((h, e.code)).or_default().1 += 1;
            }
        }

        let mut used = vec![false; self.errors.len()];
        let mut counts = Vec::with_capacity(errors.len());
        let mut followed = Vec::new();
        for e in errors {
            let line = e.line.saturating_sub(1);
            let now = now_of(line);
            let alone = |h: usize| in_hunk.get(&(h, e.code)) == Some(&(1, 1));
            let distance = |p: Place| match (now, p) {
                (Place::Line(a), Place::Line(b)) if a == b => Some(0),
                (Place::Hunk(h, a), Place::Hunk(k, b))
                    if h == k && (a.abs_diff(b) <= NEAR || alone(h)) =>
                {
                    Some(a.abs_diff(b))
                }
                _ => None,
            };
            let matched = (0..self.errors.len())
                .filter(|&i| !used[i] && self.errors[i].code == e.code)
                .filter_map(|i| was[i].and_then(distance).map(|dist| (dist, i)))
                .min();
            let attempts = match matched {
                Some((_, i)) => {
                    used[i] = true;
                    let tried = match now {
                        Place::Hunk(..) => true,
                        Place::Line(_) => near_unaimed(line),
                    };
                    self.errors[i].attempts + u32::from(tried)
                }
                None => 0,
            };
            counts.push(attempts);
            followed.push(Followed {
                code: e.code,
                line,
                attempts,
                shown: true,
            });
        }
        if broken {
            for (i, f) in self.errors.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let line = match was[i] {
                    Some(Place::Line(n)) => n,
                    Some(Place::Hunk(h, off)) => {
                        let n = &d.hunks[h].1;
                        (n.start + off).min(n.end.saturating_sub(1)).max(n.start)
                    }
                    None => continue,
                };
                followed.push(Followed {
                    line,
                    shown: false,
                    ..f.clone()
                });
            }
        }
        followed.truncate(FOLLOWED_MOST);
        let tally = Tally {
            text: hash(text),
            lines,
            errors: followed,
            marked: from_zero(others),
        };
        Some((tally, counts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(errors: &[(&'static str, usize)]) -> Vec<Seen> {
        errors
            .iter()
            .map(|&(code, line)| Seen { code, line })
            .collect()
    }

    /// Checks each (text, errors) in turn, as `check` would, and returns the last counts.
    fn run(steps: &[(&str, &[(&'static str, usize)])]) -> Vec<u32> {
        let marked: Vec<_> = steps.iter().map(|(t, e)| (*t, *e, &[][..])).collect();
        run_marked(&marked)
    }

    /// One check: the text, its errors (code, line), and its other messages' lines.
    type Step<'a> = (&'a str, &'a [(&'static str, usize)], &'a [usize]);

    /// The same, with the lines of the compiler's other messages (warnings) for each step.
    fn run_marked(steps: &[Step]) -> Vec<u32> {
        let (text, errors, others) = steps[0];
        let (mut tally, mut counts) = Tally::first(text, &seen(errors), others).unwrap();
        for (text, errors, others) in &steps[1..] {
            let broken = errors.iter().any(|(c, _)| hides_others(c));
            (tally, counts) = tally.next(text, &seen(errors), others, broken).unwrap();
        }
        counts
    }

    fn owned(steps: &[(String, Vec<(&'static str, usize)>)]) -> Vec<u32> {
        let borrowed: Vec<(&str, &[(&'static str, usize)])> = steps
            .iter()
            .map(|(t, e)| (t.as_str(), e.as_slice()))
            .collect();
        run(&borrowed)
    }

    #[test]
    fn edits_near_an_error_count_and_rechecks_do_not() {
        let t = |attempt: &str| format!("a\nb\nc\n// {attempt}\nbad\nd\ne\nf\ng\nh\n");
        let (a, b, c) = (t("1"), t("2"), t("3"));
        let e: &[(&str, usize)] = &[("C0203", 5)];
        assert_eq!(run(&[(&a, e), (&a, e), (&a, e)]), [0]);
        assert_eq!(run(&[(&a, e), (&b, e), (&c, e)]), [2]);
        assert_eq!(run(&[(&a, e), (&b, e), (&c, e), (&a, e)]), [3]);
    }

    #[test]
    fn edits_far_from_an_error_do_not_count() {
        // The review's case: four errors, fixed one an edit from the top. The last, never
        // touched, mustn't be counted at all.
        let at = [2, 7, 12, 17];
        let lines = |fixed: usize| {
            (1..=20)
                .map(|i| match at.iter().position(|&l| l == i) {
                    Some(k) if k < fixed => format!("ok{i}"),
                    Some(_) => format!("bad{i}"),
                    None => format!("line{i}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let all = [("C0113", 2), ("C0204", 7), ("C0117", 12), ("C0230", 17)];
        let steps: Vec<_> = (0..4).map(|f| (lines(f), all[f..].to_vec())).collect();
        assert_eq!(owned(&steps), [0]);
    }

    #[test]
    fn errors_on_neighbouring_lines_fixed_one_by_one_are_not_counted() {
        // The re-check's case: four errors on four lines in a row, fixed from the top. Each
        // fix changed its own error's line, so it was an attempt at that one only.
        let lines = |fixed: usize| {
            (0..4)
                .map(|i| {
                    if i < fixed {
                        format!("let v{i} = None;")
                    } else {
                        format!("let v{i} = null;")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let steps: Vec<_> = (0..4)
            .map(|f| (lines(f), (f..4).map(|i| ("C0113", i + 1)).collect()))
            .collect();
        assert_eq!(owned(&steps), [0]);
    }

    #[test]
    fn edits_in_two_places_count_only_where_they_were_made() {
        // The re-check's case: each save changes a header comment and a comment in the last
        // function. The errors in between are untouched.
        let file = |n: usize| {
            let mut s = format!("// header {n}\n\n\n\n");
            for f in 0..4 {
                s.push_str(&format!("fn F{f}\n  return bad\nend\n\n"));
            }
            s.push_str(&format!("fn Last\n  // note {n}\nend\n"));
            s
        };
        let errs: Vec<(&'static str, usize)> = (0..4).map(|f| ("C0204", 6 + 4 * f)).collect();
        let steps: Vec<_> = (0..5).map(|n| (file(n), errs.clone())).collect();
        assert_eq!(owned(&steps), [0, 0, 0, 0]);
    }

    #[test]
    fn a_count_never_moves_to_an_error_nobody_touched() {
        // A, at line 3, is brought to three by comments beside it; B, at line 12, has the
        // same code and is never touched. One save fixes A and edits a comment far below.
        let file = |a_fixed: bool, n: usize, below: usize| {
            format!(
                "fn A\n  // try {n}\n  {}\nend\n\n\n\n\n\nfn B\n\n  return bad\nend\n\n\n\n// {below}\n",
                if a_fixed { "return ok" } else { "return bad" }
            )
        };
        let both = vec![("C0204", 3), ("C0204", 12)];
        let mut steps: Vec<_> = (0..4).map(|n| (file(false, n, 0), both.clone())).collect();
        steps.push((file(true, 3, 1), vec![("C0204", 12)]));
        assert_eq!(owned(&steps), [0]);
    }

    #[test]
    fn an_error_keeps_its_count_when_lines_above_it_come_and_go() {
        let t = |above: usize, attempt: usize| {
            format!(
                "top\n{}gap\ngap\ngap\ngap\nfn\n// try {attempt}\nbad\nend\n",
                "pad\n".repeat(above)
            )
        };
        let (a, b, c, d) = (t(0, 1), t(0, 2), t(5, 2), t(5, 3));
        // One attempt, then five lines added far above: not an attempt, but it's followed
        // to its new line, and the next attempt there counts.
        assert_eq!(
            run(&[
                (&a, &[("C0113", 8)]),
                (&b, &[("C0113", 8)]),
                (&c, &[("C0113", 13)])
            ]),
            [1]
        );
        assert_eq!(
            run(&[
                (&a, &[("C0113", 8)]),
                (&b, &[("C0113", 8)]),
                (&c, &[("C0113", 13)]),
                (&d, &[("C0113", 13)])
            ]),
            [2]
        );
        // And when lines above it are taken away.
        let e = t(0, 3);
        assert_eq!(
            run(&[
                (&c, &[("C0113", 13)]),
                (&d, &[("C0113", 13)]),
                (&e, &[("C0113", 8)])
            ]),
            [1]
        );
    }

    #[test]
    fn identical_errors_keep_their_own_counts() {
        // F's `null` stuck; a new function with the same error is added above it.
        let f = |n: usize| format!("fn F\n// {n}\nreturn null\nend\n");
        let mut steps: Vec<_> = (0..4).map(|n| (f(n), vec![("C0113", 3)])).collect();
        steps.push((
            format!("fn G\nreturn null\nend\n\n\n\n{}", f(3)),
            vec![("C0113", 2), ("C0113", 9)],
        ));
        // G's is new. F's keeps its count (one more, as G landed within three lines of it).
        let counts = owned(&steps);
        assert_eq!(counts[0], 0, "{counts:?}");
        assert!(counts[1] >= STUCK_AFTER, "{counts:?}");

        // F's stuck, a G added below, then F fixed: G's is new, not five.
        let mut steps: Vec<_> = (0..4).map(|n| (f(n), vec![("C0113", 3)])).collect();
        let below = format!("{}\n\n\n\nfn G\nreturn null\nend\n", f(3));
        steps.push((below.clone(), vec![("C0113", 3), ("C0113", 10)]));
        steps.push((
            below.replacen("return null", "return None", 1),
            vec![("C0113", 10)],
        ));
        assert_eq!(owned(&steps), [0]);
    }

    #[test]
    fn different_guesses_at_one_error_are_one_error() {
        // Each guess changes the message (`P` has no member `Size`, then `Count`...): the
        // code and the place are the same, so it's the same error.
        let steps: Vec<_> = ["Length", "Size", "Count", "Len"]
            .iter()
            .map(|g| (format!("fn F\nlet n = p.{g}\nend\n"), vec![("C0203", 2)]))
            .collect();
        assert_eq!(owned(&steps), [3]);
    }

    #[test]
    fn a_syntax_error_hides_an_error_without_forgetting_it() {
        let ok = |n: usize| format!("fn F\nlet n = p.Len{n}\nend\n");
        let slip = "fn F\nlet n = (p.Len\nend\n";
        let (a, b, c) = (ok(1), ok(2), ok(3));
        let e: &[(&str, usize)] = &[("C0203", 2)];
        assert_eq!(
            run(&[(&a, e), (&b, e), (slip, &[("C0110", 2)]), (&c, e)]),
            [2]
        );
        // An error that hides nothing (here a stray `null`, C0113) doesn't keep it: it's gone.
        assert_eq!(
            run(&[(&a, e), (&b, e), (slip, &[("C0113", 2)]), (&c, e)]),
            [0]
        );
        assert!(hides_others("C0110") && !hides_others("C0113") && !hides_others("C0120"));
    }

    #[test]
    fn line_endings_alone_are_no_attempt() {
        let lf = "a\nb\nbad\n";
        let crlf = "a\r\nb\r\nbad\r\n";
        let no_end = "a\nb\nbad";
        let e: &[(&str, usize)] = &[("C0113", 3)];
        assert_eq!(run(&[(lf, e), (crlf, e), (no_end, e), (lf, e)]), [0]);
    }

    #[test]
    fn the_diff_finds_each_changed_stretch() {
        let h = |s: &str| s.lines().map(hash).collect::<Vec<_>>();
        let d = diff(&h("a\nb\nc\nd\ne\nf\ng"), &h("A\nb\nc\nd\ne\nF\ng"));
        assert_eq!(d.hunks, [(0..1, 0..1), (5..6, 5..6)]);
        let d = diff(&h("a\nb\nc"), &h("a\nx\ny\nb\nc"));
        assert_eq!(d.hunks, [(1..1, 1..3)]);
        assert_eq!(d.old_to_new, [Some(0), Some(3), Some(4)]);
        let d = diff(&h("a\nb\nc"), &h("a\nc"));
        assert_eq!(d.hunks, [(1..2, 1..1)]);
        // Lines that aren't unique ("}") are matched by what surrounds them.
        let d = diff(&h("f\n}\ng\n}\nh\n}"), &h("f\n}\nG\n}\nh\n}"));
        assert_eq!(d.hunks, [(2..3, 2..3)]);
        assert_eq!(
            increasing_run(&[(0, 3), (1, 1), (2, 2), (3, 0)]),
            [(1, 1), (2, 2)]
        );
    }

    #[test]
    fn a_file_too_long_is_not_followed() {
        let long = "x\n".repeat(LINES_MOST + 1);
        assert!(Tally::first(&long, &[], &[]).is_none());
        let (t, _) = Tally::first("x\n", &[], &[]).unwrap();
        assert!(t.next(&long, &[], &[], false).is_none());
    }

    #[test]
    fn filling_holes_near_an_error_is_no_attempt_at_it() {
        // The third pass's case: holes (warnings) around an untouched error, filled one a
        // check. Each fill changes a warning's line, so it's aimed at that hole.
        let file = |filled: usize| {
            let line = |k: usize, name: &str| {
                if k < filled {
                    format!("  let {name} = 1")
                } else {
                    format!("  let {name} = todo()")
                }
            };
            format!(
                "fn F\n{}\n{}\n  let c = bad\n{}\n{}\nend\n",
                line(0, "a"),
                line(1, "b"),
                line(2, "d"),
                line(3, "e")
            )
        };
        let holes = |filled: usize| -> Vec<usize> { [2, 3, 5, 6][filled..].to_vec() };
        let texts: Vec<String> = (0..5).map(file).collect();
        let others: Vec<Vec<usize>> = (0..5).map(holes).collect();
        let e: &[(&str, usize)] = &[("C0204", 4)];
        let steps: Vec<_> = (0..5)
            .map(|i| (texts[i].as_str(), e, others[i].as_slice()))
            .collect();
        assert_eq!(run_marked(&steps), [0]);
    }

    #[test]
    fn writing_on_below_an_error_is_no_attempt_at_it() {
        // New lines written one a check under an untouched error: only the first, right
        // next to it, counts.
        let file = |n: usize| {
            let mut s = "fn F\n  let s = bad\n".to_string();
            for i in 0..n {
                s.push_str(&format!("  let y{i} = 1\n"));
            }
            s + "end\n"
        };
        let steps: Vec<_> = (0..5).map(|n| (file(n), vec![("C0204", 2)])).collect();
        assert_eq!(owned(&steps), [1]);
    }

    #[test]
    fn a_line_rewritten_as_a_block_is_the_same_error() {
        // The third pass's case: fixes that alternate between one line and a block, so the
        // error moves within its hunk. The only error of its code there is the same one.
        let one = |g: &str| format!("fn F\n  let n = p.{g}\nend\n");
        let block = |g: &str| {
            format!(
                "fn F\n  let t = 1\n  let u = 2\n  let v = 3\n  let w = 4\n  let n = p.{g}\nend\n"
            )
        };
        let steps = vec![
            (one("Length"), vec![("C0203", 2)]),
            (one("Size"), vec![("C0203", 2)]),
            (block("Count"), vec![("C0203", 6)]),
            (block("Len"), vec![("C0203", 6)]),
            (one("Length"), vec![("C0203", 2)]),
        ];
        assert_eq!(owned(&steps), [4]);
    }

    #[test]
    fn reindenting_is_no_attempt() {
        let e: &[(&str, usize)] = &[("C0204", 2), ("C0204", 3)];
        let a = "fn F\n  bad\n  bad\nend\n";
        let b = "fn F\n      bad\n      bad\nend\n";
        let c = "fn F\n\tbad\n\tbad\nend\n";
        assert_eq!(run(&[(a, e), (b, e), (c, e), (a, e)]), [0, 0]);
    }

    #[test]
    fn peek_reads_without_counting() {
        let (t, _) = Tally::first("a\nbad\n", &seen(&[("C0113", 2)]), &[]).unwrap();
        let (t, _) = t
            .next("a2\nbad\n", &seen(&[("C0113", 2)]), &[], false)
            .unwrap();
        assert_eq!(t.peek("a2\nbad\n", &seen(&[("C0113", 2)])), [1]);
        assert_eq!(t.peek("other\n", &seen(&[("C0113", 2)])), [0]);
    }
}
