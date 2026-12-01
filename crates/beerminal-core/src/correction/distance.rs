//! How many typing slips separate two words.

/// The number of single-character insertions, deletions, substitutions and
/// swaps of neighbours needed to turn `a` into `b`.
#[must_use]
pub fn typo_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // Three rolling rows of the classic table: two back, previous, current.
    let mut before: Vec<usize> = vec![0; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current: Vec<usize> = vec![0; b.len() + 1];

    for (i, &from) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, &to) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(from != to);
            let mut best = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
            if i > 0 && j > 0 && from == b[j - 1] && a[i - 1] == to {
                best = best.min(before[j - 1] + 1);
            }
            current[j + 1] = best;
        }
        std::mem::swap(&mut before, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::typo_distance;

    #[test]
    fn counts_each_kind_of_slip_once() {
        assert_eq!(typo_distance("git", "git"), 0);
        assert_eq!(typo_distance("gti", "git"), 1, "swap");
        assert_eq!(typo_distance("gt", "git"), 1, "missing letter");
        assert_eq!(typo_distance("gitt", "git"), 1, "extra letter");
        assert_eq!(typo_distance("gut", "git"), 1, "wrong letter");
        assert_eq!(typo_distance("stauts", "status"), 1);
        assert_eq!(typo_distance("dokcre", "docker"), 2);
        assert_eq!(typo_distance("", "ls"), 2);
        assert_eq!(typo_distance("ñu", "un"), 2);
    }
}
