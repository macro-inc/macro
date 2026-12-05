//! Finds the `)` that closes a `(` without parsing what lies between, so the
//! parser can tell an arrow function's parameters from a parenthesized
//! expression by what follows that `)` (`=>` or not) and parse the text once.
//!
//! One scan from a `(` records the match of every `(` inside it, so each byte
//! is scanned at most once however deep the nesting. The scan knows strings,
//! templates (with nested substitutions), comments and regular expressions.
//! A scan that cannot finish (an unclosed string, mismatched brackets)
//! reports nothing, and the text is parsed as an expression, which then
//! reports the real error.
//!
//! Whether a `/` divides or starts a regular expression follows ECMAScript's
//! choice of goal symbol, from one state: whether the previous token ends an
//! operand (`Previous::Operand`).
//!
//! | Previous token | Ends an operand |
//! | --- | --- |
//! | a name that is not one of `REGEX_AFTER_WORDS` (`this`, `null`, `x`) | yes |
//! | any word after `.` or `?.` (`b.delete`) | yes |
//! | a number (`7.`, `1e+3`, `.5`, `0x1F`), a string, a template's end, a regular expression | yes |
//! | `)` closing an expression; `]` | yes |
//! | `}` closing an object literal | yes |
//! | postfix `!`, `++` or `--` (after a token that ends an operand) | yes |
//! | `)` of an `if`/`while`/`for`/`for await`/`catch` head; a block's `}`; `;`; `=>` | no (a statement or body starts) |
//! | one of `REGEX_AFTER_WORDS` (`return`, `typeof`, `await`, …) | no |
//! | any other punctuator or operator, `${`, prefix `!`/`++`/`--`, `...` | no |
//!
//! A `{` opens a block after a statement head's `)`, any other `)` (a
//! function body), `=>`, `;`, a block's `{` or `}`, or `do`/`else`/`try`/
//! `finally`; anywhere else it opens an object literal.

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
    /// `(` at this offset; `head` when it is an `if`/`while`/`for`/`catch`
    /// head, after which a statement starts.
    Paren {
        /// Offset of the `(`.
        start: usize,
        /// Whether it is a statement head.
        head: bool,
    },
    /// `[`.
    Bracket,
    /// `{`: a block (`true`) or an object literal.
    Brace(bool),
    /// `${` inside a template.
    Substitution,
}

/// The previous significant token, as far as the next `/` and `{` care.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Previous {
    /// An operand: `/` after it is division.
    Operand,
    /// A punctuator or operator other than the ones below.
    Punctuator,
    /// `=>`, `;`, a block's `{` or `}`, `)`: a `{` after it opens a block.
    BlockStart,
    /// A keyword after which `/` starts a regular expression.
    Keyword,
}

/// Words after which a `/` starts a regular expression (an expression or a
/// statement follows them).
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
    "try",
    "finally",
];

/// Words after which a `{` opens a block.
const BLOCK_AFTER_WORDS: &[&str] = &["do", "else", "try", "finally"];

/// Words whose `(` is a statement head.
const HEAD_WORDS: &[&str] = &["if", "while", "for", "catch"];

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

    /// The end of a word (a name, a keyword or a number) starting at `index`.
    /// A number may end in `.` (`7.`), have a fraction and a signed exponent.
    fn word_end(&self, start: usize) -> usize {
        let mut index = start;
        while self.at(index).is_some_and(is_word_byte) {
            index += 1;
        }
        let is_number = self.at(start).is_some_and(|b| b.is_ascii_digit());
        if !is_number {
            return index;
        }
        let is_radix = self.at(start) == Some(b'0')
            && matches!(
                self.at(start + 1),
                Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B')
            );
        if !is_radix && self.at(index) == Some(b'.') {
            index += 1;
            while self.at(index).is_some_and(is_word_byte) {
                index += 1;
            }
        }
        let ends_in_exponent =
            !is_radix && matches!(self.at(index.saturating_sub(1)), Some(b'e' | b'E'));
        if ends_in_exponent && matches!(self.at(index), Some(b'+' | b'-')) {
            index += 1;
            while self.at(index).is_some_and(is_word_byte) {
                index += 1;
            }
        }
        index
    }

    /// Scans from the `(` at `open` to its `)`, recording every match.
    /// Returns the offset of that `)`, or `None` when the scan cannot finish.
    fn run(&mut self, open: usize) -> Option<usize> {
        let mut stack: Vec<Open> = Vec::new();
        let mut index = open;
        let mut previous = Previous::Punctuator;
        // The last two words, to recognize `if (`, `for await (`, `do {`.
        let mut last_word: &[u8] = b"";
        let mut word_before: &[u8] = b"";
        // After `.` or `?.` a word is a property name, an operand even when
        // it is spelled like a keyword (`b.delete / 2`).
        let mut after_dot = false;

        loop {
            let byte = self.at(index)?;
            let mut dot = false;
            let regex_allowed = previous != Previous::Operand;
            let word_token = is_word_byte(byte);
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => {
                    index += 1;
                    continue;
                }
                b'/' if self.at(index + 1) == Some(b'/') => {
                    while self.at(index).is_some() && !self.line_terminator_at(index) {
                        index += 1;
                    }
                    continue;
                }
                b'/' if self.at(index + 1) == Some(b'*') => {
                    index += 2;
                    while !(self.at(index)? == b'*' && self.at(index + 1) == Some(b'/')) {
                        index += 1;
                    }
                    index += 2;
                    continue;
                }
                b'/' if regex_allowed => {
                    index += 1;
                    let mut in_class = false;
                    loop {
                        if self.line_terminator_at(index) {
                            return None;
                        }
                        match self.at(index)? {
                            b'\\' if self.line_terminator_at(index + 1) => return None,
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
                    previous = Previous::Operand;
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
                    previous = Previous::Operand;
                }
                b'`' => {
                    let (next, opened) = self.template_body(index + 1)?;
                    index = next;
                    if opened {
                        stack.push(Open::Substitution);
                        previous = Previous::Punctuator;
                    } else {
                        previous = Previous::Operand;
                    }
                }
                b'(' => {
                    let head = HEAD_WORDS.iter().any(|w| w.as_bytes() == last_word)
                        || (last_word == b"await" && word_before == b"for");
                    stack.push(Open::Paren { start: index, head });
                    index += 1;
                    previous = Previous::Punctuator;
                }
                b')' => {
                    let Some(Open::Paren { start, head }) = stack.pop() else {
                        return None;
                    };
                    self.matches.push((start, index));
                    if start == open {
                        return Some(index);
                    }
                    index += 1;
                    // After a statement head a statement starts; after any
                    // other `)` an operand has ended. A `{` after either
                    // opens a block (a body).
                    previous = if head {
                        Previous::BlockStart
                    } else {
                        Previous::Operand
                    };
                    if !head {
                        // Remember that a `{` here would be a body.
                        if self.next_significant(index) == Some(b'{') {
                            previous = Previous::BlockStart;
                        }
                    }
                }
                b'[' => {
                    stack.push(Open::Bracket);
                    index += 1;
                    previous = Previous::Punctuator;
                }
                b']' => {
                    let Some(Open::Bracket) = stack.pop() else {
                        return None;
                    };
                    index += 1;
                    previous = Previous::Operand;
                }
                b'{' => {
                    let block = previous == Previous::BlockStart
                        || (previous == Previous::Keyword
                            && BLOCK_AFTER_WORDS.iter().any(|w| w.as_bytes() == last_word));
                    stack.push(Open::Brace(block));
                    index += 1;
                    previous = if block {
                        Previous::BlockStart
                    } else {
                        Previous::Punctuator
                    };
                }
                b'}' => match stack.pop()? {
                    Open::Brace(block) => {
                        index += 1;
                        previous = if block {
                            Previous::BlockStart
                        } else {
                            Previous::Operand
                        };
                    }
                    Open::Substitution => {
                        let (next, opened) = self.template_body(index + 1)?;
                        index = next;
                        if opened {
                            stack.push(Open::Substitution);
                            previous = Previous::Punctuator;
                        } else {
                            previous = Previous::Operand;
                        }
                    }
                    Open::Paren { .. } | Open::Bracket => return None,
                },
                b';' => {
                    index += 1;
                    previous = Previous::BlockStart;
                }
                b'=' if self.at(index + 1) == Some(b'>') => {
                    index += 2;
                    previous = Previous::BlockStart;
                }
                b'+' | b'-' if self.at(index + 1) == Some(byte) => {
                    // `++` / `--` keep what came before: after an operand they
                    // are postfix, before one prefix.
                    index += 2;
                }
                b'!' if self.at(index + 1) != Some(b'=') => {
                    // `!` after an operand is TypeScript's postfix non-null
                    // (`b! / 2`); before one it is `not`.
                    index += 1;
                    if previous != Previous::Operand {
                        previous = Previous::Punctuator;
                    }
                }
                b'.' if self.at(index + 1).is_some_and(|b| b.is_ascii_digit()) => {
                    // `.5`: a number.
                    index = self.word_end(index + 1);
                    previous = Previous::Operand;
                }
                b'.' if self.at(index + 1) == Some(b'.') && self.at(index + 2) == Some(b'.') => {
                    // `...`: a spread or rest; an expression follows.
                    index += 3;
                    previous = Previous::Punctuator;
                }
                b'.' => {
                    index += 1;
                    previous = Previous::Punctuator;
                    dot = true;
                }
                _ if word_token => {
                    let start = index;
                    index = self.word_end(start);
                    let word = self.bytes.get(start..index).unwrap_or(b"");
                    let keyword =
                        !after_dot && REGEX_AFTER_WORDS.iter().any(|w| w.as_bytes() == word);
                    previous = if keyword {
                        Previous::Keyword
                    } else {
                        Previous::Operand
                    };
                    word_before = if after_dot { b"" } else { last_word };
                    last_word = if after_dot { b"" } else { word };
                    after_dot = false;
                    continue;
                }
                _ => {
                    index += 1;
                    previous = Previous::Punctuator;
                }
            }
            if !word_token {
                word_before = b"";
                last_word = b"";
                after_dot = dot;
            }
        }
    }

    /// The first byte after `index` that is not white space or a comment.
    fn next_significant(&self, mut index: usize) -> Option<u8> {
        loop {
            match self.at(index)? {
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
                byte => return Some(byte),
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

#[cfg(test)]
mod test;
