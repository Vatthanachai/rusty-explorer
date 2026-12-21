//! rf-win's `collate`: the user's own order for characters. Windows has its collation tables (pinyin for Han, gojūon for kana);
//! Linux's are in each program's ICU or glibc, which this crate does not link: characters the sort's own weights cannot place keep
//! their code point order, and texts compare without letter case first.

use std::cmp::Ordering;

/// Two characters `rf_core::sort` cannot place by its weights: their code points.
pub fn compare_chars(a: char, b: char) -> Ordering {
    a.cmp(&b)
}

/// Two short texts (the group headers of "Group by › Name"): without letter case first, then as they are.
pub fn compare_strs(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letter_case_comes_second() {
        assert_eq!(compare_strs("apple", "Banana"), Ordering::Less);
        assert_eq!(compare_strs("B", "b"), Ordering::Less);
        assert_eq!(compare_strs("b", "b"), Ordering::Equal);
        assert_eq!(compare_chars('白', '苹'), '白'.cmp(&'苹'));
    }
}
