Write a function that finds every pair of positions whose numbers add up to a target.

```cairn
List<(int, int)> PairsSummingTo(List<int> nums, int target)
```

Return each pair of positions `(i, j)` with `i < j` and `nums[i] + nums[j] == target`,
ordered by `i` and then by `j`.
