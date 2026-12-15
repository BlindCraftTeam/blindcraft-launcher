//! Version numbers as BlindCraft tags write them: `v0.1.0`, `0.2`, `1.0.0-beta.2`.

use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    /// Numeric parts, at least one (`[0, 1, 0]`).
    parts: Vec<u64>,
    /// The part after `-`, if any (`beta.2`). A pre-release sorts before the plain version.
    pre: Option<String>,
}

impl Version {
    /// Reads `v0.1.0`, `V1.2`, `1.2.3-rc.1`, `1.2.3+build`, or a tag with a word in front such as
    /// `release-2026.3.2` `release/3.2.5` or `app_v1.0`. `None` when no number follows the optional word and `v`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = strip_word_prefix(text);
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let text = text.split('+').next().unwrap_or(text);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) if !pre.is_empty() => (core, Some(pre.to_string())),
            _ => (text, None),
        };
        let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
        let parts = parts.filter(|p| !p.is_empty())?;
        Some(Self { parts, pre })
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }

    fn part(&self, i: usize) -> u64 {
        self.parts.get(i).copied().unwrap_or(0)
    }
}

/// `release-2026.3.2` → `2026.3.2`: drops a leading word of letters and the `-`, `_`, `/` or space
/// after it, when a number (or `v` and a number) comes next.
fn strip_word_prefix(text: &str) -> &str {
    let word_end = text.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(text.len());
    if word_end == 0 {
        return text;
    }
    let Some(rest) = text[word_end..].strip_prefix(['-', '_', '/', ' ']) else { return text };
    let number = rest.strip_prefix(['v', 'V']).unwrap_or(rest);
    if number.starts_with(|c: char| c.is_ascii_digit()) {
        rest
    } else {
        text
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let len = self.parts.len().max(other.parts.len());
        for i in 0..len {
            match self.part(i).cmp(&other.part(i)) {
                Ordering::Equal => {}
                unequal => return unequal,
            }
        }
        match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => compare_pre(a, b),
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Semver pre-release order: dot-separated parts, numbers numerically and before words.
fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let core: Vec<String> = self.parts.iter().map(u64::to_string).collect();
        f.write_str(&core.join("."))?;
        if let Some(pre) = &self.pre {
            write!(f, "-{pre}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn parses_tags() {
        assert_eq!(v("v0.1.0").to_string(), "0.1.0");
        assert_eq!(v("V2.3").to_string(), "2.3");
        assert_eq!(v("1.0.0-beta.2+abc").to_string(), "1.0.0-beta.2");
        assert!(Version::parse("latest").is_none());
        assert!(Version::parse("v").is_none());
        assert!(Version::parse("1..2").is_none());
    }

    #[test]
    fn parses_tags_with_a_word_in_front() {
        assert_eq!(v("release-2026.3.2").to_string(), "2026.3.2");
        assert_eq!(v("app_v1.0-beta.1").to_string(), "1.0-beta.1");
        assert_eq!(v("Release 2.1").to_string(), "2.1");
        assert_eq!(v("release/3.2.5").to_string(), "3.2.5");
        assert!(v("release-2026.3.2") > v("release-2026.3.1"));
        assert!(Version::parse("release-latest").is_none());
        assert!(Version::parse("release").is_none());
    }

    #[test]
    fn orders() {
        assert!(v("0.1.1") > v("v0.1.0"));
        assert!(v("0.10.0") > v("0.9.9"));
        assert_eq!(v("1.0"), v("1.0.0").clone().max(v("1.0")));
        assert_eq!(v("1.0").cmp(&v("1.0.0")), Ordering::Equal);
        assert!(v("1.0.0-beta") < v("1.0.0"));
        assert!(v("1.0.0-beta.2") < v("1.0.0-beta.10"));
        assert!(v("1.0.0-alpha") < v("1.0.0-beta"));
        assert!(v("1.0.0-1") < v("1.0.0-alpha"));
    }
}
