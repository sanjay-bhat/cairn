// Benchmark: breadth-first search over a square grid with random walls.
// Compiled to WebAssembly (wasm32-unknown-unknown) and run in the same engine as Cairn.

use std::collections::{HashSet, VecDeque};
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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Cell {
    row: i32,
    col: i32,
}

#[no_mangle]
pub extern "C" fn run(size: i32) -> i64 {
    let mut seed: i64 = 12345;
    let mut walls: Vec<bool> = Vec::new();
    for _ in 0..size * size {
        seed = seed * 48271 % 2147483647;
        walls.push(seed % 100 < 28);
    }
    walls[0] = false;

    let mut queue: VecDeque<(Cell, i32)> = VecDeque::new();
    let mut visited: HashSet<Cell, BuildHasherDefault<Fx>> = HashSet::default();
    let start = Cell { row: 0, col: 0 };
    queue.push_back((start, 0));
    visited.insert(start);
    let mut reached: i64 = 0;
    let mut farthest = 0;
    while let Some((cell, steps)) = queue.pop_front() {
        reached += 1;
        if steps > farthest {
            farthest = steps;
        }
        let around = [
            Cell { row: cell.row - 1, col: cell.col },
            Cell { row: cell.row + 1, col: cell.col },
            Cell { row: cell.row, col: cell.col - 1 },
            Cell { row: cell.row, col: cell.col + 1 },
        ];
        for next in around {
            let inside = next.row >= 0 && next.row < size && next.col >= 0 && next.col < size;
            if inside && !walls[(next.row * size + next.col) as usize] && visited.insert(next) {
                queue.push_back((next, steps + 1));
            }
        }
    }
    reached * 100000 + farthest as i64
}
