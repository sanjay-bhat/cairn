//! Following a file's errors from one edit to the next, for `cairn mcp` (decision 0038), so
//! that `check` can say when the edits an agent makes near an error aren't fixing it.
//!
//! An error is its code and its place. Its message isn't part of it: an agent trying one
//! member name after another gets a new message each time, and is still stuck on the same
//! error. Its place moves when lines above it are added or removed, so each check works
//! out which lines changed since the last one (the lines both texts begin and end with are
//! the ones that didn't) and moves every error it was following to its new line.
//!
//! Only an edit that comes within `NEAR` lines of an error counts as an attempt at it: an
//! agent working through a file's errors one by one hasn't tried the ones it hasn't reached.
//! An error a syntax slip hides is kept, not forgotten, until the file parses again.

use std::hash::{Hash, Hasher};

/// How many attempts an error survives before it's stuck.
pub const STUCK_AFTER: u32 = 3;
/// How close an edit has to come to an error, in lines, to count as an attempt at it.
pub const NEAR: usize = 3;
/// Files with more lines than this aren't followed: a line's hash is kept for each line.
pub const LINES_MOST: usize = 50_000;
/// The most errors followed in one file, those a syntax slip hides included.
const FOLLOWED_MOST: usize = 400;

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
}

fn hash<T: Hash + ?Sized>(t: &T) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// A hash of each line, or `None` for a file too long to follow.
fn line_hashes(text: &str) -> Option<Vec<u64>> {
    let mut out = Vec::new();
    for line in text.lines() {
        if out.len() == LINES_MOST {
            return None;
        }
        out.push(hash(line));
    }
    Some(out)
}

/// Where an error the last check saw is now.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Moved {
    /// On a line that didn't change: this one now.
    To(usize),
    /// On a line that was edited.
    Edited,
}

impl Tally {
    /// The first check of a file: every error new. `None` if the file is too long to follow.
    pub fn first(text: &str, errors: &[Seen]) -> Option<(Tally, Vec<u32>)> {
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
    /// each error is matched with the one it was (same code, same place once moved), and
    /// counts one more attempt if the edit came within `NEAR` lines of it. `broken` (the
    /// file has a syntax error) keeps the errors that have gone, since the slip may be
    /// hiding them. `None` if the file is now too long to follow.
    pub fn next(&self, text: &str, errors: &[Seen], broken: bool) -> Option<(Tally, Vec<u32>)> {
        if hash(text) == self.text {
            return Some((self.clone(), self.peek(text, errors)));
        }
        let lines = line_hashes(text)?;
        let (old, new) = (&self.lines, &lines);
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let (old_end, new_end) = (old.len() - suffix, new.len() - suffix);
        let moved = |line: usize| {
            if line < prefix {
                Moved::To(line)
            } else if line >= old_end {
                Moved::To(line - old_end + new_end)
            } else {
                Moved::Edited
            }
        };
        let edited = |line: usize| line >= prefix && line < new_end;
        // An insertion or deletion of whole lines changes none: it is at `prefix`.
        let near = |line: usize| line + NEAR >= prefix && line < new_end.max(prefix + 1) + NEAR;

        let mut used = vec![false; self.errors.len()];
        let mut counts = Vec::with_capacity(errors.len());
        let mut followed = Vec::new();
        for e in errors {
            let line = e.line.saturating_sub(1);
            let wanted = if edited(line) {
                Moved::Edited
            } else {
                Moved::To(line)
            };
            let was = self
                .errors
                .iter()
                .enumerate()
                .position(|(i, f)| !used[i] && f.code == e.code && moved(f.line) == wanted);
            let attempts = match was {
                Some(i) => {
                    used[i] = true;
                    self.errors[i].attempts + u32::from(near(line))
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
                if !used[i] {
                    let line = match moved(f.line) {
                        Moved::To(l) => l,
                        Moved::Edited => prefix,
                    };
                    followed.push(Followed {
                        line,
                        shown: false,
                        ..f.clone()
                    });
                }
            }
        }
        followed.truncate(FOLLOWED_MOST);
        let tally = Tally {
            text: hash(text),
            lines,
            errors: followed,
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
        let (mut tally, mut counts) = Tally::first(steps[0].0, &seen(steps[0].1)).unwrap();
        for (text, errors) in &steps[1..] {
            let broken = errors.iter().any(|(c, _)| c.starts_with("C01"));
            (tally, counts) = tally.next(text, &seen(errors), broken).unwrap();
        }
        counts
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
        // The reviewer's case: four errors, five lines apart, fixed one an edit from the top.
        // The last, never touched, mustn't be counted at all.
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
        let errs = |fixed: usize| -> Vec<(&'static str, usize)> {
            [("C0113", 2), ("C0204", 7), ("C0117", 12), ("C0230", 17)][fixed..].to_vec()
        };
        let texts: Vec<String> = (0..4).map(lines).collect();
        let errors: Vec<Vec<(&'static str, usize)>> = (0..4).map(errs).collect();
        let steps: Vec<(&str, &[(&'static str, usize)])> = (0..4)
            .map(|i| (texts[i].as_str(), errors[i].as_slice()))
            .collect();
        assert_eq!(run(&steps), [0]);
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
    }

    #[test]
    fn identical_errors_keep_their_own_counts() {
        // F's `null` stuck; a new function with the same error is added above it.
        let f = |n: usize| format!("fn F\n// {n}\nreturn null\nend\n");
        let g = "fn G\nreturn null\nend\n";
        let steps_before: Vec<String> = (0..4).map(f).collect();
        let with_g = format!("{g}{}", steps_before[3]);
        let mut steps: Vec<(&str, &[(&'static str, usize)])> = steps_before
            .iter()
            .map(|t| (t.as_str(), &[("C0113", 3)][..]))
            .collect();
        steps.push((&with_g, &[("C0113", 2), ("C0113", 6)]));
        // The new one starts from nothing, and F's keeps its count (one more, since G was
        // added within three lines of it).
        let counts = run(&steps);
        assert_eq!(counts[0], 0, "{counts:?}");
        assert!(counts[1] >= STUCK_AFTER, "{counts:?}");

        // F's stuck, a G added below, then F fixed: G's is one edit old, not five.
        let below = format!("{}fn G\nreturn null\nend\n", steps_before[3]);
        let fixed = below.replace("return null\nend\nfn G", "return None\nend\nfn G");
        let mut steps: Vec<(&str, &[(&'static str, usize)])> = steps_before
            .iter()
            .map(|t| (t.as_str(), &[("C0113", 3)][..]))
            .collect();
        steps.push((&below, &[("C0113", 3), ("C0113", 6)]));
        steps.push((&fixed, &[("C0113", 6)]));
        let counts = run(&steps);
        assert!(counts[0] <= 1, "{counts:?}");
    }

    #[test]
    fn different_guesses_at_one_error_are_one_error() {
        // Each guess changes the message (`P` has no member `Size`, then `Count`...): the
        // code and the place are the same, so it's the same error.
        let t = |guess: &str| format!("fn F\nlet n = p.{guess}\nend\n");
        let texts: Vec<String> = ["Length", "Size", "Count", "Len"]
            .iter()
            .map(|g| t(g))
            .collect();
        let steps: Vec<(&str, &[(&'static str, usize)])> = texts
            .iter()
            .map(|t| (t.as_str(), &[("C0203", 2)][..]))
            .collect();
        assert_eq!(run(&steps), [3]);
    }

    #[test]
    fn a_syntax_slip_hides_an_error_without_forgetting_it() {
        let ok = |n: usize| format!("fn F\nlet n = p.Len{n}\nend\n");
        let slip = "fn F\nlet n = (p.Len\nend\n";
        let (a, b, c) = (ok(1), ok(2), ok(3));
        let e: &[(&str, usize)] = &[("C0203", 2)];
        assert_eq!(
            run(&[(&a, e), (&b, e), (slip, &[("C0110", 2)]), (&c, e)]),
            [2]
        );
        // Without the slip being a syntax error, a vanished error is forgotten.
        assert_eq!(
            run(&[(&a, e), (&b, e), (slip, &[("C0204", 2)]), (&c, e)]),
            [0]
        );
    }

    #[test]
    fn a_file_too_long_is_not_followed() {
        let long = "x\n".repeat(LINES_MOST + 1);
        assert!(Tally::first(&long, &[]).is_none());
        let (t, _) = Tally::first("x\n", &[]).unwrap();
        assert!(t.next(&long, &[], false).is_none());
    }

    #[test]
    fn peek_reads_without_counting() {
        let (t, _) = Tally::first("a\nbad\n", &seen(&[("C0113", 2)])).unwrap();
        let (t, _) = t.next("a2\nbad\n", &seen(&[("C0113", 2)]), false).unwrap();
        assert_eq!(t.peek("a2\nbad\n", &seen(&[("C0113", 2)])), [1]);
        assert_eq!(t.peek("other\n", &seen(&[("C0113", 2)])), [0]);
    }
}
