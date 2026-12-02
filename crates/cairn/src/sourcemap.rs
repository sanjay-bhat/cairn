//! A module's lines as a source map, and back: the form Binaryen's `wasm-opt` reads and
//! writes, so the lines survive optimisation (decision 0034).
//!
//! Only what that takes: one source file, no names, and mappings on a single line, where
//! each segment's "column" is an instruction's offset in the module.

use crate::json::{self, Value};
use cairn_compiler::codegen::lines::Lines;
use cairn_compiler::diag::json_str;

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// One signed number in the base-64 form source maps use: the sign in the lowest bit,
/// five bits a digit, and a sixth bit saying more digits follow.
fn vlq(n: i64, out: &mut String) {
    let mut rest = if n < 0 { ((-n) << 1) | 1 } else { n << 1 } as u64;
    loop {
        let mut digit = (rest & 31) as usize;
        rest >>= 5;
        if rest > 0 {
            digit |= 32;
        }
        out.push(DIGITS[digit] as char);
        if rest == 0 {
            return;
        }
    }
}

/// The numbers of one segment, or `None` if it isn't well formed.
fn segment(text: &str) -> Option<Vec<i64>> {
    let mut out = Vec::new();
    let (mut value, mut shift) = (0u64, 0u32);
    for c in text.bytes() {
        let digit = DIGITS.iter().position(|d| *d == c)? as u64;
        value |= (digit & 31).checked_shl(shift)?;
        if digit & 32 != 0 {
            shift += 5;
            if shift > 60 {
                return None;
            }
            continue;
        }
        let magnitude = (value >> 1) as i64;
        out.push(if value & 1 == 1 {
            -magnitude
        } else {
            magnitude
        });
        (value, shift) = (0, 0);
    }
    (shift == 0).then_some(out)
}

/// The source map for `lines`.
pub fn write(lines: &Lines) -> String {
    let mut mappings = String::new();
    let (mut offset, mut line, mut column) = (0i64, 0i64, 0i64);
    for (i, &(at, l, c)) in lines.entries.iter().enumerate() {
        if i > 0 {
            mappings.push(',');
        }
        vlq(i64::from(at) - offset, &mut mappings);
        offset = i64::from(at);
        // A place with no line: a segment with only where it is.
        if l == 0 {
            continue;
        }
        // Lines and columns count from 0 in a source map, and there is one source.
        let (l, c) = (i64::from(l) - 1, i64::from(c) - 1);
        vlq(0, &mut mappings);
        vlq(l - line, &mut mappings);
        vlq(c - column, &mut mappings);
        (line, column) = (l, c);
    }
    format!(
        "{{\"version\":3,\"sources\":[{}],\"names\":[],\"mappings\":{}}}",
        json_str(&lines.file),
        json_str(&mappings)
    )
}

/// The lines a source map holds, for the file called `file`. `None` if it can't be read.
pub fn read(text: &str, file: &str) -> Option<Lines> {
    let map = json::parse(text).ok()?;
    let Value::Str(mappings) = map.get("mappings") else {
        return None;
    };
    let mut entries = Vec::new();
    let (mut offset, mut line, mut column) = (0i64, 0i64, 0i64);
    // Mappings are split into lines by `;`: a module is one line, so there are none, but
    // a second line would start its columns again.
    for group in mappings.split(';') {
        for part in group.split(',').filter(|p| !p.is_empty()) {
            let numbers = segment(part)?;
            offset += numbers.first()?;
            let at = u32::try_from(offset).ok()?;
            if numbers.len() >= 4 {
                line += numbers[2];
                column += numbers[3];
                entries.push((
                    at,
                    u32::try_from(line + 1).ok()?,
                    u32::try_from(column + 1).ok()?,
                ));
            } else {
                entries.push((at, 0, 0));
            }
        }
    }
    Some(Lines {
        file: file.to_string(),
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_source_maps_write_them() {
        // The examples everyone checks a VLQ encoder against.
        for (n, text) in [
            (0, "A"),
            (1, "C"),
            (-1, "D"),
            (15, "e"),
            (16, "gB"),
            (-16, "hB"),
            (123, "2H"),
            (1000, "w+B"),
        ] {
            let mut out = String::new();
            vlq(n, &mut out);
            assert_eq!(out, text, "{n}");
            assert_eq!(segment(text), Some(vec![n]), "{text}");
        }
        assert_eq!(segment("AAgBC"), Some(vec![0, 0, 16, 1]));
        assert_eq!(segment("g"), None);
        assert_eq!(segment("A!"), None);
    }

    #[test]
    fn lines_survive_the_trip_through_a_source_map() {
        let lines = Lines {
            file: "a \"b\".crn".to_string(),
            entries: vec![
                (30, 3, 5),
                (31, 3, 9),
                (90, 1, 1),
                (4000, 250, 80),
                (4001, 0, 0),
                (4100, 2, 2),
            ],
        };
        let map = write(&lines);
        assert!(
            map.starts_with("{\"version\":3,\"sources\":[\"a \\\"b\\\".crn\"],"),
            "{map}"
        );
        assert!(!map.contains(';'));
        assert_eq!(read(&map, &lines.file), Some(lines));
    }

    #[test]
    fn a_map_that_cannot_be_read_gives_nothing() {
        for bad in [
            "",
            "{}",
            "{\"mappings\":3}",
            "{\"mappings\":\"g\"}",
            "{\"mappings\":\"D\"}",
        ] {
            assert_eq!(read(bad, "a.crn"), None, "{bad}");
        }
        assert_eq!(read("{\"mappings\":\"\"}", "a.crn").unwrap().entries, []);
    }
}
