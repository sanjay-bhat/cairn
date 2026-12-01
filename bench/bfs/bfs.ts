// Benchmark: breadth-first search over a square grid with random walls.
// JavaScript's Set compares objects by identity, so the visited set holds each cell's
// number (row * size + col); the cells themselves are still objects, as in Cairn.

type Cell = { row: number; col: number };

export function run(size: number): bigint {
  let seed = 12345;
  const walls: boolean[] = [];
  for (let i = 0; i < size * size; i++) {
    seed = (seed * 48271) % 2147483647;
    walls.push(seed % 100 < 28);
  }
  walls[0] = false;

  // A queue as an array with a moving head: JavaScript has no deque.
  const queue: [Cell, number][] = [];
  let head = 0;
  const visited = new Set<number>();
  queue.push([{ row: 0, col: 0 }, 0]);
  visited.add(0);
  let reached = 0;
  let farthest = 0;
  while (head < queue.length) {
    const [cell, steps] = queue[head++];
    reached += 1;
    if (steps > farthest) farthest = steps;
    const around: Cell[] = [
      { row: cell.row - 1, col: cell.col }, { row: cell.row + 1, col: cell.col },
      { row: cell.row, col: cell.col - 1 }, { row: cell.row, col: cell.col + 1 },
    ];
    for (const next of around) {
      const inside = next.row >= 0 && next.row < size && next.col >= 0 && next.col < size;
      const key = next.row * size + next.col;
      if (inside && !walls[key] && !visited.has(key)) {
        visited.add(key);
        queue.push([next, steps + 1]);
      }
    }
  }
  return BigInt(reached) * 100000n + BigInt(farthest);
}
