// Benchmark: breadth-first search over a square grid with random walls.
// Compiled to WebAssembly (wasm32-unknown-unknown) and run in the same engine as Cairn.

use std::collections::{HashSet, VecDeque};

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
    let mut visited: HashSet<Cell> = HashSet::new();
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
