Write a function that finds the length of the shortest path through a grid.

```cairn
int? ShortestPath(List<string> grid)
```

Each string is a row, and every row has the same length. `S` is the start and `E` the end
(there is exactly one of each), `#` is a wall and `.` is open. A move goes one cell up, down,
left or right, never through a wall or off the grid. Return the fewest moves from `S` to `E`,
or `None` if `E` can't be reached.
