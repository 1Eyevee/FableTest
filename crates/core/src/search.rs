//! Search: how well a name matches a query, and sums written as text.

/// How well `name` matches `query`: 1 best, 3 weakest, and `None` when it does not match at all.
/// An empty query matches everything.
pub fn rank(name: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let name = name.to_lowercase();
    let q = query.to_lowercase();
    if name.starts_with(&q) {
        Some(1)
    } else if name
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(&q))
    {
        Some(2)
    } else if name.contains(&q) {
        Some(3)
    } else {
        None
    }
}

/// The answer to `text` when it is nothing but a sum: digits, `+ - * /`, brackets, and spaces.
/// Returns `None` for anything else, and for a division by zero.
pub fn sum(text: &str) -> Option<f64> {
    if text.len() > 64
        || !text.bytes().all(|b| {
            b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b'.' | b' ')
        })
    {
        return None;
    }
    // A lone number is a search term, not a sum.
    if !text.bytes().any(|b| b.is_ascii_digit())
        || !text.bytes().any(|b| matches!(b, b'+' | b'-' | b'*' | b'/'))
    {
        return None;
    }
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    let v = p.expr()?;
    p.skip();
    if p.i != p.b.len() || !v.is_finite() {
        return None;
    }
    Some(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    /// The next byte that is not a space.
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.b.get(self.i).copied()
    }
    fn skip(&mut self) {
        while self.b.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        while let Some(c) = self.peek() {
            if c == b'+' {
                self.i += 1;
                v += self.term()?;
            } else if c == b'-' {
                self.i += 1;
                v -= self.term()?;
            } else {
                break;
            }
        }
        Some(v)
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.factor()?;
        while let Some(c) = self.peek() {
            if c == b'*' {
                self.i += 1;
                v *= self.factor()?;
            } else if c == b'/' {
                self.i += 1;
                let d = self.factor()?;
                if d == 0.0 {
                    return None;
                }
                v /= d;
            } else {
                break;
            }
        }
        Some(v)
    }
    fn factor(&mut self) -> Option<f64> {
        if self.eat(b'-') {
            return Some(-self.factor()?);
        }
        if self.eat(b'+') {
            return self.factor();
        }
        if self.eat(b'(') {
            let v = self.expr()?;
            return self.eat(b')').then_some(v);
        }
        let start = self.i;
        while self
            .b
            .get(self.i)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
        {
            self.i += 1;
        }
        if self.i == start {
            return None;
        }
        std::str::from_utf8(&self.b[start..self.i])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums_are_answered_and_other_text_is_left_alone() {
        assert_eq!(sum("2+3*4"), Some(14.0));
        assert_eq!(sum("(2+3)*4"), Some(20.0));
        assert_eq!(sum(" -5 + 2.5 "), Some(-2.5));
        assert_eq!(sum("7/2"), Some(3.5));
        assert_eq!(sum("2*(3+4)-1"), Some(13.0));
        assert_eq!(sum("1/0"), None, "never divide by zero");
        assert_eq!(sum("2+"), None);
        assert_eq!(sum("5"), None, "a lone number is a search term");
        assert_eq!(sum("abc"), None);
        assert_eq!(sum(""), None);
        assert_eq!(sum("5 apples"), None);
        assert_eq!(sum("1..2+1"), None);
    }
    #[test]
    fn names_are_ranked_by_how_well_they_match() {
        assert_eq!(rank("Notepad", "note"), Some(1));
        assert_eq!(rank("My Notes.txt", "note"), Some(2));
        assert_eq!(rank("Television", "vis"), Some(3));
        assert_eq!(rank("Notepad", "xyz"), None);
        assert_eq!(rank("anything", ""), Some(0));
        assert_eq!(rank("设置", "设"), Some(1));
    }
}
