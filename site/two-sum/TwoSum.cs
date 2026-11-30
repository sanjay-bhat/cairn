using System;
using System.Collections.Generic;
using Xunit;

public static class Solution
{
    /// <summary>The indices of the two numbers in nums that add up to target, or null.</summary>
    public static (int, int)? TwoSum(int[] nums, int target)
    {
        var seen = new Dictionary<int, int>(); // value -> index
        for (int i = 0; i < nums.Length; i++)
        {
            if (seen.TryGetValue(target - nums[i], out int j))
            {
                return (j, i);
            }
            seen[nums[i]] = i;
        }
        return null;
    }

    public static void Main()
    {
        var answer = TwoSum(new[] { 2, 7, 11, 15 }, 9);
        Console.WriteLine(answer switch
        {
            (int a, int b) => $"indices {a} and {b}",
            null => "no pair",
        });
    }
}

public class TwoSumTests
{
    [Fact]
    public void FindsThePair() =>
        Assert.Equal((0, 1), Solution.TwoSum(new[] { 2, 7, 11, 15 }, 9));

    [Fact]
    public void UsesEachNumberOnce()
    {
        Assert.Equal((0, 1), Solution.TwoSum(new[] { 3, 3 }, 6));
        Assert.Null(Solution.TwoSum(new[] { 3 }, 6));
    }
}
