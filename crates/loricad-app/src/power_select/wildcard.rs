//! `*` and `?` in a text to look for.

/// Whether `text` fits `pattern`, where `*` matches any run and `?` any
/// one character, ignoring case.
pub(crate) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    wildcard(&p, &t)
}

/// `*` matches any run and `?` any one character, ignoring case.
fn wildcard(pattern: &[char], text: &[char]) -> bool {
    // Remember the last `*` and how much text it has taken so far; a later
    // mismatch retries with that star taking one more character. Linear in
    // practice, where trying every split of every star is exponential.
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == '?' || c.eq_ignore_ascii_case(&text[t]) => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((sp, st)) => {
                    star = Some((sp, st + 1));
                    p = sp + 1;
                    t = st + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}
