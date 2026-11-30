/// Rewrites the Go regular expression forms that Rust's engine reads
/// differently: `\Q...\E` quoting, literal braces outside repetitions, and
/// literal `[`, `&&`, `--` and `~~` inside character classes.
pub(crate) fn from_go(pattern: &str) -> String {
    let mut output = String::with_capacity(pattern.len());
    let mut rest = pattern;
    let mut class = false;
    // The next class member is the first one, where `]` is literal.
    let mut first = false;
    while let Some(c) = rest.chars().next() {
        if let Some(quoted) = rest.strip_prefix(r"\Q") {
            let (literal, after) = quoted.split_once(r"\E").unwrap_or((quoted, ""));
            output.push_str(&regex::escape(literal));
            rest = after;
            first = false;
            continue;
        }
        let mut length = c.len_utf8();
        if c == '\\' {
            length += rest[1..].chars().next().map_or(0, char::len_utf8);
            output.push_str(&rest[..length]);
            first = false;
        } else if class {
            match c {
                ']' if !first => {
                    class = false;
                    output.push(c);
                }
                '[' if rest.starts_with("[:") && rest.contains(":]") => {
                    length = rest.find(":]").map_or(1, |end| end + 2);
                    output.push_str(&rest[..length]);
                }
                '[' | ']' | '&' | '~' => {
                    output.push('\\');
                    output.push(c);
                }
                // A doubled dash is set difference in Rust; in Go the second
                // one is an ordinary range end.
                '-' if rest.starts_with("--") => {
                    output.push_str(r"-\-");
                    length = 2;
                }
                _ => output.push(c),
            }
            first = false;
        } else if c == '[' {
            class = true;
            first = true;
            output.push(c);
            if rest[1..].starts_with('^') {
                output.push('^');
                length = 2;
            }
        } else if c == '{' && !is_repetition(rest) {
            output.push_str(r"\{");
        } else {
            output.push(c);
        }
        rest = &rest[length..];
    }
    output
}

/// Whether the text starts with `{n}`, `{n,}` or `{n,m}`.
fn is_repetition(text: &str) -> bool {
    let Some((body, _)) = text[1..].split_once('}') else {
        return false;
    };
    let (minimum, maximum) = body.split_once(',').unwrap_or((body, ""));
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    !minimum.is_empty() && digits(minimum) && digits(maximum)
}

#[cfg(test)]
mod tests {
    use super::from_go;
    use regex::Regex;

    #[test]
    fn go_only_syntax_keeps_its_meaning() {
        for (pattern, matching, other) in [
            (r"\Qa.b\E+", "a.bb", "axb"),
            (r"\Qopen", "open", "close"),
            ("order {id}", "order {id}", "order id"),
            ("a{2,}", "caab", "cab"),
            ("a{", "a{", "b"),
            ("[[]x", "[x", "x"),
            ("[]a]x", "]x", "bx"),
            ("[^]a]x", "bx", "ax"),
            ("[a&&b]x", "&x", "cx"),
            ("[~~]x", "~x", "cx"),
            ("[+--]x", ",x", "cx"),
            ("[[:digit:]_]x", "5x", "cx"),
            (r"(?i)no-?reply@.+\.com", "NOREPLY@a.com", "me@a.com"),
        ] {
            let compiled = Regex::new(&from_go(pattern)).unwrap();
            assert!(compiled.is_match(matching), "{pattern} {matching}");
            assert!(!compiled.is_match(other), "{pattern} {other}");
        }
        assert_eq!(from_go("trailing\\"), "trailing\\");
    }
}
