// Benchmark: build a JSON text, parse it by hand into a tree, and add the tree up.
// Compiled to WebAssembly (wasm32-unknown-unknown) and run in the same engine as Cairn.

use std::collections::HashMap;
use std::fmt::Write;
use std::hash::{BuildHasherDefault, Hasher};

// Rust's own hasher is built to resist attackers who choose the keys, and is slow for it.
// This is the simple multiply-and-rotate one that rustc itself uses, so the comparison is
// with Rust written for speed.
#[derive(Default)]
struct Fx(u64);

impl Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_i32(&mut self, n: i32) {
        self.write_u64(n as u64);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

type Fields = HashMap<String, Json, BuildHasherDefault<Fx>>;

enum Json {
    Null,
    Bool(bool),
    Num(i32),
    Str(String),
    Arr(Vec<Json>),
    Obj(Fields),
}

fn parse_string(s: &[u8], at: usize) -> (String, usize) {
    let mut end = at;
    while s[end] != b'"' {
        end += 1;
    }
    (String::from_utf8_lossy(&s[at..end]).into_owned(), end + 1)
}

fn parse_array(s: &[u8], at: usize) -> (Json, usize) {
    let mut items = Vec::new();
    if s[at] == b']' {
        return (Json::Arr(items), at + 1);
    }
    let mut pos = at;
    loop {
        let (item, next) = parse_value(s, pos);
        items.push(item);
        pos = next + 1;
        if s[next] == b']' {
            return (Json::Arr(items), pos);
        }
    }
}

fn parse_object(s: &[u8], at: usize) -> (Json, usize) {
    let mut fields = Fields::default();
    if s[at] == b'}' {
        return (Json::Obj(fields), at + 1);
    }
    let mut pos = at;
    loop {
        let (key, after_key) = parse_string(s, pos + 1);
        let (value, next) = parse_value(s, after_key + 1);
        fields.insert(key, value);
        pos = next + 1;
        if s[next] == b'}' {
            return (Json::Obj(fields), pos);
        }
    }
}

fn parse_value(s: &[u8], at: usize) -> (Json, usize) {
    match s[at] {
        b'{' => parse_object(s, at + 1),
        b'[' => parse_array(s, at + 1),
        b'"' => {
            let (text, next) = parse_string(s, at + 1);
            (Json::Str(text), next)
        }
        b't' => (Json::Bool(true), at + 4),
        b'f' => (Json::Bool(false), at + 5),
        b'n' => (Json::Null, at + 4),
        _ => {
            let mut end = at;
            while end < s.len() && s[end].is_ascii_digit() {
                end += 1;
            }
            let n = std::str::from_utf8(&s[at..end]).unwrap().parse().unwrap();
            (Json::Num(n), end)
        }
    }
}

fn weigh(value: &Json) -> i64 {
    match value {
        Json::Null => 1,
        Json::Bool(b) => if *b { 2 } else { 3 },
        Json::Num(n) => *n as i64,
        Json::Str(text) => text.len() as i64,
        Json::Arr(items) => items.iter().fold(items.len() as i64, |sum, item| sum + weigh(item)),
        Json::Obj(fields) => fields.iter().fold(0, |sum, (key, v)| sum + key.len() as i64 + weigh(v)),
    }
}

fn document(count: i32) -> String {
    let mut seed: i64 = 2024;
    let mut text = String::from("[");
    for i in 0..count {
        seed = seed * 48271 % 2147483647;
        let score = seed % 1000;
        let active = if seed % 2 == 0 { "true" } else { "false" };
        if i > 0 {
            text.push(',');
        }
        write!(text, "{{\"id\":{i},\"name\":\"item-{i}\",\"tags\":[\"red\",\"green\",\"blue\"],\"score\":{score},\"active\":{active},\"meta\":{{\"depth\":{},\"note\":null}}}}", i % 7).unwrap();
    }
    text.push(']');
    text
}

#[no_mangle]
pub extern "C" fn run(count: i32) -> i64 {
    let text = document(count);
    let (tree, end) = parse_value(text.as_bytes(), 0);
    weigh(&tree) * 10 + (end % 10) as i64
}
