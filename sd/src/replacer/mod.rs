use std::borrow::Cow;

use crate::{Result, unescape};

use regex::bytes::Regex;

#[cfg(test)]
mod tests;
mod validate;

pub use validate::{InvalidReplaceCapture, validate_replace};

pub struct Replacer {
    regex: Regex,
    replace_with: Vec<u8>,
    is_literal: bool,
    replacements: usize,
}

impl Replacer {
    pub fn new(
        look_for: String,
        replace_with: String,
        is_literal: bool,
        flags: Option<String>,
        replacements: usize,
    ) -> Result<Self> {
        let (look_for, replace_with) = if is_literal {
            (regex::escape(&look_for), replace_with.into_bytes())
        } else {
            validate_replace(&replace_with)?;

            (look_for, unescape::unescape(&replace_with).into_bytes())
        };

        let has_word_flag = flags.as_deref().is_some_and(|f| f.contains('w'));
        let build_regex = |pattern: &str| {
            let mut regex = regex::bytes::RegexBuilder::new(pattern);
            regex.multi_line(true);

            if let Some(flags) = flags.as_deref() {
                flags.chars().for_each(|c| {
                    #[rustfmt::skip]
                    match c {
                        'c' => { regex.case_insensitive(false); },
                        'i' => { regex.case_insensitive(true); },
                        'm' => {},
                        'e' => { regex.multi_line(false); },
                        's' => {
                            if !flags.contains('m') {
                                regex.multi_line(false);
                            }
                            regex.dot_matches_new_line(true);
                        },
                        'w' => {},
                        _ => {},
                    };
                });
            }

            regex.build()
        };

        let regex = if has_word_flag {
            if !is_literal {
                // Validate the unwrapped pattern first so invalid regexes
                // (including unbalanced groups like `a)(b`) fail with the same
                // parse error as without `-f w`.
                build_regex(&look_for)?;
            }
            let wrapped = format!("\\b(?:{look_for})\\b");
            match build_regex(&wrapped) {
                Ok(re) => re,
                // If the standalone pattern was valid, wrapping may fail
                // syntax when `(?x)` leaves a trailing `# comment` that eats
                // the closing `)\b`; terminate the comment with `\n`.
                Err(regex::Error::Syntax(_)) if !is_literal => {
                    build_regex(&format!("\\b(?:{look_for}\n)\\b"))?
                }
                Err(err) => return Err(err.into()),
            }
        } else {
            build_regex(&look_for)?
        };

        Ok(Self {
            regex,
            replace_with,
            is_literal,
            replacements,
        })
    }

    pub fn replace<'a>(&'a self, content: &'a [u8]) -> Cow<'a, [u8]> {
        let regex = &self.regex;
        let limit = self.replacements;
        let use_color = false;
        if self.is_literal {
            Self::replacen(
                regex,
                limit,
                content,
                use_color,
                regex::bytes::NoExpand(&self.replace_with),
            )
        } else {
            Self::replacen(
                regex,
                limit,
                content,
                use_color,
                &*self.replace_with,
            )
        }
    }

    /// A modified form of [`regex::bytes::Regex::replacen`] that supports
    /// coloring replacements
    pub fn replacen<'haystack, R: regex::bytes::Replacer>(
        regex: &regex::bytes::Regex,
        limit: usize,
        haystack: &'haystack [u8],
        _use_color: bool,
        mut rep: R,
    ) -> Cow<'haystack, [u8]> {
        let mut it = regex.captures_iter(haystack).enumerate().peekable();
        if it.peek().is_none() {
            return Cow::Borrowed(haystack);
        }
        let mut new = Vec::with_capacity(haystack.len());
        let mut last_match = 0;
        for (i, cap) in it {
            // unwrap on 0 is OK because captures only reports matches
            let m = cap.get(0).unwrap();
            new.extend_from_slice(&haystack[last_match..m.start()]);
            rep.replace_append(&cap, &mut new);
            last_match = m.end();
            if limit > 0 && i >= limit - 1 {
                break;
            }
        }
        new.extend_from_slice(&haystack[last_match..]);
        Cow::Owned(new)
    }
}
