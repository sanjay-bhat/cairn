use std::collections::HashMap;

/// The indices of the two numbers in `nums` that add up to `target`, if there are any.
fn two_sum(nums: &[i32], target: i32) -> Option<(usize, usize)> {
    let mut seen: HashMap<i32, usize> = HashMap::new(); // value -> index
    for (i, &n) in nums.iter().enumerate() {
        if let Some(&j) = seen.get(&(target - n)) {
            return Some((j, i));
        }
        seen.insert(n, i);
    }
    None
}

fn main() {
    let answer = two_sum(&[2, 7, 11, 15], 9);
    println!("{}", match answer {
        Some((a, b)) => format!("indices {a} and {b}"),
        None => "no pair".to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_pair() {
        assert_eq!(two_sum(&[2, 7, 11, 15], 9), Some((0, 1)));
    }

    #[test]
    fn uses_each_number_once() {
        assert_eq!(two_sum(&[3, 3], 6), Some((0, 1)));
        assert_eq!(two_sum(&[3], 6), None);
    }
}
