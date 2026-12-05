//! Finds the `)` that closes a `(` without parsing what lies between, so the
//! parser can tell an arrow function's parameters from a parenthesized
//! expression by what follows that `)` (`=>` or not) and parse the text once.
//!
//! One scan from a `(` records the match of every `(` inside it, so each byte
//! is scanned at most once however deep the nesting. The scan knows strings,
//! templates (with nested substitutions), comments and regular expressions;
//! whether a `/` starts a regular expression is decided by the token before
//! it, as JavaScript tokenizers do. A scan that cannot finish (an unclosed
//! string, mismatched brackets) reports nothing, and the text is parsed as an
//! expression, which then reports the real error.

use super::Parser;

/// What follows the `)` that closes a `(`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterParen {
    /// `=>`: arrow parameters.
    Arrow,
    /// `:`: maybe an arrow with a result type, maybe `c ? (x) : y`.
    Colon {
        /// Offset just past the `)`.
        after_close: usize,
    },
    /// Anything else, or no matching `)`: an expression.
    Other,
}

/// An open bracket during a scan.
#[derive(Debug, Clone, Copy)]
enum Open {
    /// `(` at this offset.
    Paren(usize),
    /// `[`.
    Bracket,
    /// `{`.
    Brace,
    /// `${` inside a template.
    Substitution,
}

/// Words after which a `/` starts a regular expression.
const REGEX_AFTER_WORDS: &[&str] = &[
    "return",
    "typeof",
    "void",
    "delete",
    "await",
    "in",
    "instanceof",
    "new",
    "throw",
    "yield",
    "case",
    "do",
    "else",
    "of",
];

/// Whether `byte` can be part of an identifier or a number.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// The scan of one region: records `(` to `)` matches.
struct Scan<'s> {
    /// The source.
    bytes: &'s [u8],
    /// Matches found: offset of `(` to offset of its `)`.
    matches: Vec<(usize, usize)>,
}

impl Scan<'_> {
    /// The byte at `index`.
    fn at(&self, index: usize) -> Option<u8> {
        self.bytes.get(index).copied()
    }

    /// Whether a line terminator starts at `index`.
    fn line_terminator_at(&self, index: usize) -> bool {
        match self.at(index) {
            Some(b'\n' | b'\r') => true,
            // U+2028 and U+2029 are E2 80 A8 and E2 80 A9.
            Some(0xE2) => {
                self.at(index + 1) == Some(0x80) && matches!(self.at(index + 2), Some(0xA8 | 0xA9))
            }
            _ => false,
        }
    }

    /// Skips a template body from `index` (just inside a backtick or after a
    /// substitution's `}`). Returns the next index and whether a substitution
    /// was opened (`false`: the template ended).
    fn template_body(&self, mut index: usize) -> Option<(usize, bool)> {
        loop {
            match self.at(index)? {
                b'\\' => index += 2,
                b'`' => return Some((index + 1, false)),
                b'$' if self.at(index + 1) == Some(b'{') => return Some((index + 2, true)),
                _ => index += 1,
            }
        }
    }

    /// Scans from the `(` at `open` to its `)`, recording every match.
    /// Returns the offset of that `)`, or `None` when the scan cannot finish.
    fn run(&mut self, open: usize) -> Option<usize> {
        let mut stack: Vec<Open> = Vec::new();
        let mut index = open;
        // Whether a `/` here would start a regular expression.
        let mut regex_allowed = true;

        loop {
            let byte = self.at(index)?;
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => index += 1,
                b'/' if self.at(index + 1) == Some(b'/') => {
                    while self.at(index).is_some() && !self.line_terminator_at(index) {
                        index += 1;
                    }
                }
                b'/' if self.at(index + 1) == Some(b'*') => {
                    index += 2;
                    while !(self.at(index)? == b'*' && self.at(index + 1) == Some(b'/')) {
                        index += 1;
                    }
                    index += 2;
                }
                b'/' if regex_allowed => {
                    index += 1;
                    let mut in_class = false;
                    loop {
                        if self.line_terminator_at(index) {
                            return None;
                        }
                        match self.at(index)? {
                            b'\\' => index += 1,
                            b'[' => in_class = true,
                            b']' => in_class = false,
                            b'/' if !in_class => break,
                            _ => {}
                        }
                        index += 1;
                    }
                    index += 1;
                    while self.at(index).is_some_and(is_word_byte) {
                        index += 1;
                    }
                    regex_allowed = false;
                }
                b'\'' | b'"' => {
                    index += 1;
                    loop {
                        match self.at(index)? {
                            b'\\'
                                if self.at(index + 1) == Some(b'\r')
                                    && self.at(index + 2) == Some(b'\n') =>
                            {
                                index += 3
                            }
                            b'\\' => index += 2,
                            b'\n' | b'\r' => return None,
                            quote if quote == byte => break,
                            _ => index += 1,
                        }
                    }
                    index += 1;
                    regex_allowed = false;
                }
                b'`' => {
                    let (next, opened) = self.template_body(index + 1)?;
                    index = next;
                    if opened {
                        stack.push(Open::Substitution);
                        regex_allowed = true;
                    } else {
                        regex_allowed = false;
                    }
                }
                b'(' => {
                    stack.push(Open::Paren(index));
                    index += 1;
                    regex_allowed = true;
                }
                b')' => {
                    let Some(Open::Paren(start)) = stack.pop() else {
                        return None;
                    };
                    self.matches.push((start, index));
                    if start == open {
                        return Some(index);
                    }
                    index += 1;
                    regex_allowed = false;
                }
                b'[' => {
                    stack.push(Open::Bracket);
                    index += 1;
                    regex_allowed = true;
                }
                b']' => {
                    let Some(Open::Bracket) = stack.pop() else {
                        return None;
                    };
                    index += 1;
                    regex_allowed = false;
                }
                b'{' => {
                    stack.push(Open::Brace);
                    index += 1;
                    regex_allowed = true;
                }
                b'}' => match stack.pop()? {
                    Open::Brace => {
                        index += 1;
                        regex_allowed = false;
                    }
                    Open::Substitution => {
                        let (next, opened) = self.template_body(index + 1)?;
                        index = next;
                        if opened {
                            stack.push(Open::Substitution);
                            regex_allowed = true;
                        } else {
                            regex_allowed = false;
                        }
                    }
                    Open::Paren(_) | Open::Bracket => return None,
                },
                b'+' | b'-' if self.at(index + 1) == Some(byte) => {
                    // `++` / `--` keep what came before: after an operand they
                    // are postfix, before one prefix.
                    index += 2;
                }
                byte if is_word_byte(byte) => {
                    let start = index;
                    while self.at(index).is_some_and(is_word_byte) {
                        index += 1;
                    }
                    let word = std::str::from_utf8(self.bytes.get(start..index)?).ok()?;
                    regex_allowed = REGEX_AFTER_WORDS.contains(&word);
                }
                _ => {
                    index += 1;
                    regex_allowed = true;
                }
            }
        }
    }
}

impl Parser<'_> {
    /// What follows the `)` that closes the `(` at `open`.
    pub(crate) fn after_matching_paren(&self, open: usize) -> AfterParen {
        let known = self.paren_matches.borrow().get(&open).copied();
        let close = match known {
            Some(close) => close,
            None => {
                let mut scan = Scan {
                    bytes: self.src.as_bytes(),
                    matches: Vec::new(),
                };
                let close = scan.run(open);
                let mut matches = self.paren_matches.borrow_mut();
                for (start, end) in scan.matches {
                    matches.insert(start, Some(end));
                }
                matches.insert(open, close);
                close
            }
        };
        let Some(close) = close else {
            return AfterParen::Other;
        };

        // The token after the `)`, past white space and comments.
        let mut rest = self.src.get(close + 1..).unwrap_or("");
        loop {
            let trimmed = rest.trim_start_matches([' ', '\t', '\n', '\r', '\u{2028}', '\u{2029}']);
            if let Some(comment) = trimmed.strip_prefix("//") {
                let end = comment
                    .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                    .unwrap_or(comment.len());
                rest = comment.get(end..).unwrap_or("");
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                rest = comment
                    .find("*/")
                    .and_then(|end| comment.get(end + 2..))
                    .unwrap_or("");
            } else {
                rest = trimmed;
                break;
            }
        }
        if rest.starts_with("=>") {
            AfterParen::Arrow
        } else if rest.starts_with(':') {
            AfterParen::Colon {
                after_close: close + 1,
            }
        } else {
            AfterParen::Other
        }
    }
}
