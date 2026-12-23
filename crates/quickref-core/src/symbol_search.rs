use std::ops::Range;

/// A ranked symbol and the UTF-8 byte ranges in its display name that matched.
#[derive(Debug)]
pub struct SymbolMatch {
    pub hit: crate::Hit,
    pub ranges: Vec<Range<usize>>,
}

// Every tier requires a subsequence; the last tier accepts any subsequence.
// ASCII bytes cannot occur inside a multibyte UTF-8 character.
pub(crate) fn matches(folded: &str, term: &str) -> bool {
    if term.len() > folded.len() {
        return false;
    }
    if term.is_ascii() {
        let mut bytes = folded.bytes();
        term.bytes().all(|c| bytes.any(|b| b == c))
    } else {
        let mut chars = folded.chars();
        term.chars().all(|c| chars.any(|b| b == c))
    }
}

// The SQLite scan uses the indexed lowercase name and doesn't allocate ranges.
// Only the displayed hits are matched again to get their highlights.
pub(crate) fn score(name: &str, folded: &str, query: &str, term: &str) -> Option<i64> {
    match_symbol(name, folded, query, term, |_| {})
}

/// Direct name matches are already ranked by the picker. For the remaining
/// symbols, find the longest whole-word query suffix that matches the name.
/// Return only that suffix for highlighting, never offsets into a parent title.
pub(crate) fn ancestor_match<'a, 'b>(
    name: &str,
    folded: &str,
    term: &'a str,
    ancestors: impl Iterator<Item = &'b str> + Clone,
) -> Option<(i64, &'a str)> {
    // All name tiers accept subsequences. One backwards pass finds the split
    // without retrying the fuzzy matcher for every possible prefix.
    let mut chars = folded.chars().rev();
    let (at, _) = term
        .char_indices()
        .rev()
        .find(|&(_, c)| !chars.any(|n| n == c))?;
    let (_, suffix) = term[at..].split_once(char::is_whitespace)?;
    let suffix = suffix.trim_start();
    let prefix = &term[..term.len() - suffix.len()];
    if !prefix
        .split_whitespace()
        .all(|word| ancestors.clone().any(|title| title.contains(word)))
    {
        return None;
    }
    score(name, folded, "", suffix).map(|rank| (rank, suffix))
}

pub(crate) fn ranges(name: &str, query: &str, term: &str) -> Vec<Range<usize>> {
    let folded = name.to_lowercase();
    let mut matches = Vec::new();
    match_symbol(name, &folded, query, term, |range| matches.push(range));

    if !name.is_ascii() {
        // Case folding can expand one character (e.g. İ). Paint whole characters
        // in the original name, even when just part of the lowercase form matched.
        let mut byte = 0;
        let mut offsets = name
            .char_indices()
            .map(|(start, c)| {
                let width: usize = c.to_lowercase().map(char::len_utf8).sum();
                let folded = byte..byte + width;
                byte += width;
                (folded, start..start + c.len_utf8())
            })
            .peekable();
        for range in &mut matches {
            while offsets.peek().is_some_and(|(f, _)| f.end <= range.start) {
                offsets.next();
            }
            let start = offsets.peek().expect("matched character").1.start;
            while offsets.peek().is_some_and(|(f, _)| f.end < range.end) {
                offsets.next();
            }
            *range = start..offsets.peek().expect("matched character").1.end;
        }
    }
    // Merge touching ranges, including multiple matches mapped to the same character.
    let mut count = 0;
    for i in 0..matches.len() {
        if count > 0 && matches[count - 1].end >= matches[i].start {
            matches[count - 1].end = matches[i].end;
        } else {
            matches[count] = matches[i].clone();
            count += 1;
        }
    }
    matches.truncate(count);
    matches
}

fn boundary(name: &str, folded: &str, at: usize) -> bool {
    if at == 0 {
        return true;
    }
    let prev = folded[..at].chars().next_back().unwrap();
    if !prev.is_alphanumeric() {
        return true;
    }
    // Acronyms like HTTPServer have a boundary at S, not at every uppercase letter.
    let b = name.as_bytes();
    name.is_ascii()
        && b[at].is_ascii_uppercase()
        && (b[at - 1].is_ascii_lowercase()
            || b[at - 1].is_ascii_digit()
            || b.get(at + 1).is_some_and(u8::is_ascii_lowercase))
}

fn match_symbol(
    name: &str,
    folded: &str,
    query: &str,
    term: &str,
    mut emit: impl FnMut(Range<usize>),
) -> Option<i64> {
    // Keep score tiers disjoint regardless of unusually long imported names.
    let score = |tier: i64, gaps: usize, start: usize| {
        (tier << 32) | ((gaps.min(65535) as i64) << 16) | start.min(65535) as i64
    };
    if term.is_empty() {
        return Some(0);
    }
    let whole = if name == query {
        Some(0)
    } else if folded == term {
        Some(1)
    } else {
        None
    };
    if let Some(tier) = whole {
        emit(0..folded.len());
        return Some(score(tier, 0, 0));
    }
    // Avoid scanning for leaf separators unless the suffix actually matches.
    if folded.ends_with(term) && folded.rsplit([':', '.', '/', '#', '\\']).next() == Some(term) {
        let start = folded.len() - term.len();
        emit(start..folded.len());
        return Some(score(2, 0, start));
    }
    let mut contiguous = None;
    for (start, _) in folded.match_indices(term) {
        let tier = if start == 0 {
            3
        } else if boundary(name, folded, start) {
            4
        } else {
            5
        };
        let candidate = (tier, start);
        if contiguous.is_none_or(|current| candidate < current) {
            contiguous = Some(candidate);
        }
        if tier < 5 {
            break;
        }
    }
    if let Some((tier, start)) = contiguous {
        emit(start..start + term.len());
        return Some(score(tier, 0, start));
    }
    if term.chars().count() < 2 {
        return None;
    }

    let subsequence = |initials: bool, emit: &mut dyn FnMut(Range<usize>)| {
        let mut needle = term.chars();
        let mut next = needle.next();
        let mut first = None;
        for (at, c) in folded.char_indices() {
            if next == Some(c) && (!initials || boundary(name, folded, at)) {
                let end = at + c.len_utf8();
                emit(at..end);
                let start = *first.get_or_insert(at);
                next = needle.next();
                if next.is_none() {
                    return Some((end - start - term.len(), start));
                }
            }
        }
        None
    };
    for (initials, tier) in [(true, 6), (false, 7)] {
        if let Some((gaps, start)) = subsequence(initials, &mut |_| {}) {
            subsequence(initials, &mut emit);
            return Some(score(tier, gaps, start));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_agrees_with_ranking() {
        for name in [
            "HTTPServer::get",
            "İtem::Écho",
            "Σ::ΟΣ",
            "à©",
            "foo.bar",
            "xyz",
        ] {
            let folded = name.to_lowercase();
            for query in [
                name, "get", "hsg", "hte", "gg", "teh", "ité", "ος", "é", "o.b", "xyz!",
            ] {
                let term = query.to_lowercase();
                assert_eq!(
                    matches(&folded, &term),
                    score(name, &folded, query, &term).is_some(),
                    "{name:?} / {query:?}"
                );
            }
        }
    }

    #[test]
    fn qualified_suffix_is_not_a_leaf() {
        let query = "map.get";
        assert!(
            score("map.getAll", "map.getall", query, query).unwrap()
                < score("api.map.get", "api.map.get", query, query).unwrap()
        );
    }

    #[test]
    fn exact_leaf_boundary_and_compact_matches_win() {
        let ordered = |query: &str, names: &[&str]| {
            let term = query.to_lowercase();
            for pair in names.windows(2) {
                let a = score(pair[0], &pair[0].to_lowercase(), query, &term).unwrap();
                let b = score(pair[1], &pair[1].to_lowercase(), query, &term).unwrap();
                assert!(
                    a < b,
                    "{query:?}: expected {:?} before {:?}",
                    pair[0],
                    pair[1]
                );
            }
        };
        ordered(
            "get",
            &[
                "get",
                "GET",
                "Map::get",
                "getAll",
                "Map::get_mut",
                "forget",
                "giveEachTask",
                "gXXeXXt",
                "gXXXXeXXXXt",
            ],
        );
        ordered("hsg", &["HTTPServer::get", "HTTPService::get", "this_log"]);
        assert_eq!(
            ranges("HTTPServer::get", "hsg", "hsg"),
            [0..1, 4..5, 12..13]
        );
        assert_eq!(score("Map", "map", "x", "x"), None);
    }

    #[test]
    fn ancestor_terms_require_a_name_suffix_and_never_duplicate_a_direct_match() {
        let name = "İtem::Écho Test";
        let folded = name.to_lowercase();
        let qualified =
            |term| ancestor_match(name, &folded, term, ["part i", "api basics"].into_iter());
        let (_, suffix) = qualified("part api  ité te").unwrap();
        assert_eq!(suffix, "ité te");
        assert_eq!(ranges(name, suffix, suffix), [0..3, 7..9, 12..15]);
        assert!(qualified("api basics").is_none());
        assert!(qualified("part other test").is_none());
        assert!(qualified("écho test").is_none());
        assert!(qualified("api").is_none());
    }

    #[test]
    fn highlights_map_back_to_original_utf8() {
        assert_eq!(ranges("İtem::Écho", "ité", "ité"), [0..3, 7..9]);
        assert_eq!(ranges("İtem", "i\u{307}t", "i\u{307}t"), [0..3]);
        assert_eq!(ranges("Σ::ΟΣ", "ος", "ος"), [4..8]);
        assert!(ranges("Map", "", "").is_empty());
    }
}
