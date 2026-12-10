//! 2.1 Lexical grammar: white space and comments, tokens, and the literal
//! productions.

use nom::Parser as _;
use nom::bytes::complete::take_while;
use nom::character::complete::satisfy;
use nom::combinator::recognize;
use nom::sequence::pair;

use super::{PResult, Parser, cut};
use crate::ast::{Ident, JsString, TemplateElement, TemplateLiteral};
use crate::diagnostic::ErrorCode;

/// `ReservedWord`, with the strict-mode and module-only words.
pub(crate) const RESERVED_WORDS: &[&str] = &[
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "let",
    "static",
    "implements",
    "interface",
    "package",
    "private",
    "protected",
    "public",
];

/// Every punctuator the lexer recognizes, longest first. The removed
/// operators (`&`, `^`, `~`, `<<`, `>>`, `>>>`, their assignments, `@`, `#`)
/// are recognized so that they can be refused by name.
const PUNCTUATORS: &[&str] = &[
    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "**", "<<", ">>",
    "&=", "|=", "^=", "{", "}", "(", ")", "[", "]", ".", ";", ",", "<", ">", "+", "-", "*", "/",
    "%", "!", "?", ":", "=", "&", "|", "^", "~", "@", "#",
];

/// Whether `word` is a `ReservedWord`.
pub(crate) fn is_reserved(word: &str) -> bool {
    RESERVED_WORDS.contains(&word)
}

/// `IdentifierStart`.
fn is_identifier_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '$' || ch == '_'
}

/// `IdentifierPart`.
fn is_identifier_part(ch: char) -> bool {
    is_identifier_start(ch) || ch.is_ascii_digit()
}

/// `LineTerminator`.
pub(crate) fn is_line_terminator(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// The `IdentifierName` at the start of `rest`, if any.
pub(crate) fn peek_identifier_name(rest: &str) -> Option<&str> {
    let result: PResult<'_, &str> = recognize(pair(
        satisfy(is_identifier_start),
        take_while(is_identifier_part),
    ))
    .parse(rest);
    result.ok().map(|(_, word)| word)
}

/// The longest punctuator at the start of `rest`, if any. `?.` before a
/// digit is `?` (OptionalChainingPunctuator).
pub(crate) fn lex_punctuator(rest: &str) -> Option<&'static str> {
    let punct = PUNCTUATORS.iter().copied().find(|p| rest.starts_with(p))?;
    if punct == "?."
        && rest
            .get(2..)
            .is_some_and(|after| after.starts_with(|ch: char| ch.is_ascii_digit()))
    {
        return Some("?");
    }
    Some(punct)
}

/// Appends code point `cp` to UTF-16 `units` (lone surrogates kept).
fn push_code_point(units: &mut Vec<u16>, cp: u32) {
    if let Ok(unit) = u16::try_from(cp) {
        units.push(unit);
    } else {
        let value = cp - 0x1_0000;
        units.push(0xD800 | ((value >> 10) as u16 & 0x3FF));
        units.push(0xDC00 | (value as u16 & 0x3FF));
    }
}

/// Names a character for E-CHAR.
fn describe_char(ch: char) -> String {
    let code = format!("U+{:04X}", u32::from(ch));
    match ch {
        '\u{0}'..='\u{1f}' | '\u{7f}' => format!("{code}, an invisible control character"),
        '\u{a0}' => format!("{code} (a no-break space), a character a reader cannot see"),
        '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}' => {
            format!("{code}, a zero-width character a reader cannot see")
        }
        ch if ch.is_whitespace() => format!("{code}, a space character other than a plain space"),
        ch => format!("`{ch}` ({code}), a character outside ASCII"),
    }
}

impl<'a> Parser<'a> {
    /// `WhiteSpace`, `LineTerminator` and `Comment` between tokens. Records
    /// the gap (G2); refuses characters 2.1 removes (E-CHAR) and HTML-like
    /// comments (E-COMMENT).
    pub(crate) fn ws(&self, i: &'a str) -> PResult<'a, ()> {
        let start = self.offset(i);
        let mut rest = i;
        let mut newline = false;

        loop {
            let mut chars = rest.chars();
            match chars.next() {
                Some(' ' | '\t') => rest = chars.as_str(),
                Some(ch) if is_line_terminator(ch) => {
                    newline = true;
                    rest = chars.as_str();
                }
                Some('/') if rest.starts_with("//") => {
                    // A `//` comment ends at any of the four line terminators,
                    // as in JavaScript (attack A23).
                    let end = rest.find(is_line_terminator).unwrap_or(rest.len());
                    rest = rest.get(end..).unwrap_or("");
                }
                Some('/') if rest.starts_with("/*") => {
                    let body = rest.get(2..).unwrap_or("");
                    let Some(end) = body.find("*/") else {
                        let at = self.offset(rest);
                        return self.refuse(
                            ErrorCode::Syntax,
                            at,
                            at + 2,
                            "a `/*` comment that is never closed",
                            "a block comment ends with `*/`",
                            Some("close the comment with `*/`".to_string()),
                        );
                    };
                    if body
                        .get(..end)
                        .is_some_and(|text| text.contains(is_line_terminator))
                    {
                        newline = true;
                    }
                    rest = body.get(end + 2..).unwrap_or("");
                }
                _ => break,
            }
        }

        let at = self.offset(rest);
        if rest.starts_with("<!--") || rest.starts_with("-->") {
            let width = if rest.starts_with("<!--") { 4 } else { 3 };
            return self.refuse(
                ErrorCode::Comment,
                at,
                at + width,
                format!("`{}`, an HTML-like comment marker", self.text(at, at + width)),
                "a module has no HTML-like comments; scripts would read the rest of the line as a comment",
                Some("use `//` for comments; for a comparison put spaces around the operators".to_string()),
            );
        }
        if let Some(ch) = rest.chars().next() {
            if ch == '\\' {
                return self.refuse(
                    ErrorCode::Char,
                    at,
                    at + 1,
                    "`\\` outside a string, an escape in a name",
                    "names are written with their plain letters so a reader sees what they are",
                    Some("use plain ASCII outside strings and comments".to_string()),
                );
            }
            let invisible = (ch < ' ' && ch != '\t') || ch == '\u{7f}';
            if invisible || u32::from(ch) > 0x7E {
                return self.refuse(
                    ErrorCode::Char,
                    at,
                    at + ch.len_utf8(),
                    describe_char(ch),
                    "outside strings, comments, templates and regular expressions a program is plain ASCII, so every name and space is one a reader can see",
                    Some("use plain ASCII outside strings and comments".to_string()),
                );
            }
        }

        self.record_gap(start, at, newline);
        Ok((rest, ()))
    }

    /// The punctuator at `i`, without consuming it.
    pub(crate) fn peek_punct(&self, i: &str) -> Option<&'static str> {
        lex_punctuator(i)
    }

    /// The `IdentifierName` at `i`, without consuming it.
    pub(crate) fn peek_word(&self, i: &'a str) -> Option<&'a str> {
        peek_identifier_name(i)
    }

    /// Whether `i` starts with the word `word`.
    pub(crate) fn at_word(&self, i: &'a str, word: &str) -> bool {
        self.peek_word(i) == Some(word)
    }

    /// Whether `i` starts with the punctuator `p`.
    pub(crate) fn at_punct(&self, i: &str, p: &str) -> bool {
        self.peek_punct(i) == Some(p)
    }

    /// `Punctuator`: `token(p)` for the punctuator `p`, matched by longest
    /// match. Returns the offset where it starts.
    pub(crate) fn punctuator(&self, i: &'a str, p: &'static str) -> PResult<'a, usize> {
        if self.peek_punct(i) != Some(p) {
            return self.expected(i, p);
        }
        let start = self.offset(i);
        let (rest, ()) = self.ws(i.get(p.len()..).unwrap_or(""))?;
        Ok((rest, start))
    }

    /// A single `>` or `<` character in a type, even when `=` or `>` follows
    /// (2.1: TypeScript rescans `>` in types).
    pub(crate) fn type_angle(&self, i: &'a str, angle: char) -> PResult<'a, usize> {
        if !i.starts_with(angle) {
            return self.expected(i, if angle == '<' { "`<`" } else { "`>`" });
        }
        let start = self.offset(i);
        let (rest, ()) = self.ws(i.get(1..).unwrap_or(""))?;
        Ok((rest, start))
    }

    /// `token(word)` for a keyword or contextual word. Returns its offset.
    pub(crate) fn keyword(&self, i: &'a str, word: &'static str) -> PResult<'a, usize> {
        if !self.at_word(i, word) {
            return self.expected(i, word);
        }
        let start = self.offset(i);
        let (rest, ()) = self.ws(i.get(word.len()..).unwrap_or(""))?;
        Ok((rest, start))
    }

    /// `IdentifierName`: any name, reserved words included (after `.` and
    /// as a property key).
    pub(crate) fn identifier_name(&self, i: &'a str) -> PResult<'a, Ident> {
        let Some(word) = self.peek_word(i) else {
            return self.expected(i, "a name");
        };
        let start = self.offset(i);
        let end = start + word.len();
        let (rest, ()) = self.ws(i.get(word.len()..).unwrap_or(""))?;
        Ok((
            rest,
            Ident {
                name: word.to_string(),
                span: self.span(start, end),
            },
        ))
    }

    /// `NumericLiteral`, rounded as ECMAScript rounds it. Returns the value
    /// and the end offset of the literal.
    pub(crate) fn numeric_literal(&self, i: &'a str) -> PResult<'a, (f64, usize)> {
        let start = self.offset(i);
        let bytes = i.as_bytes();
        let radix = match (bytes.first(), bytes.get(1)) {
            (Some(b'0'), Some(b'x' | b'X')) => Some(16),
            (Some(b'0'), Some(b'o' | b'O')) => Some(8),
            (Some(b'0'), Some(b'b' | b'B')) => Some(2),
            _ => None,
        };

        let (value, len) = match radix {
            Some(radix) => {
                let body = i.get(2..).unwrap_or("");
                let digits = self.digits(body, radix)?;
                if digits.is_empty() {
                    return self.malformed_number(
                        start,
                        2,
                        "a `0x`, `0o` or `0b` prefix with no digits",
                    );
                }
                (integer_value(&digits, radix), 2 + digits_len(body, radix))
            }
            None => self.decimal_literal(i, start)?,
        };

        let rest = i.get(len..).unwrap_or("");
        let end = start + len;
        if let Some(next) = rest.chars().next() {
            if next == 'n' {
                return self.refuse(
                    ErrorCode::Syntax,
                    start,
                    end + 1,
                    "a BigInt literal",
                    "BigInt is not part of this language",
                    Some("use an ordinary number".to_string()),
                );
            }
            if is_identifier_part(next) {
                return self.malformed_number(
                    start,
                    len + next.len_utf8(),
                    "a number directly followed by a letter or digit",
                );
            }
        }
        let (rest, ()) = self.ws(rest)?;
        Ok((rest, (value, end)))
    }

    /// `DecimalLiteral`: its value and length.
    fn decimal_literal(
        &self,
        i: &'a str,
        start: usize,
    ) -> Result<(f64, usize), nom::Err<super::PError>> {
        let mut text = String::new();
        let mut len = 0;

        let integer = self.digits(i, 10)?;
        let integer_len = digits_len(i, 10);
        if integer.len() > 1 && integer.starts_with('0') {
            let found = if i.get(..integer_len).is_some_and(|t| t.contains('_')) {
                "a separator `_` after a leading `0`"
            } else {
                "a number with a leading `0`, a legacy octal literal"
            };
            return Err(self.fatal(
                ErrorCode::Syntax,
                start,
                start + integer_len,
                found,
                "strict code has no legacy octal numbers",
                Some("write `0o17` for octal, or drop the leading zero".to_string()),
            ));
        }
        text.push_str(&integer);
        len += integer_len;

        let rest = i.get(len..).unwrap_or("");
        if rest.starts_with('.') {
            let fraction_src = rest.get(1..).unwrap_or("");
            if fraction_src.starts_with('_') {
                return Err(self.malformed_number_err(
                    start,
                    len + 2,
                    "a separator `_` next to the decimal point",
                ));
            }
            let fraction = self.digits(fraction_src, 10)?;
            if integer.is_empty() && fraction.is_empty() {
                return Err(self.malformed_number_err(start, 1, "a lone `.`"));
            }
            text.push('.');
            text.push_str(&fraction);
            len += 1 + digits_len(fraction_src, 10);
        }

        let rest = i.get(len..).unwrap_or("");
        if rest.starts_with(['e', 'E']) {
            let mut exponent_len = 1;
            let mut exponent_src = rest.get(1..).unwrap_or("");
            let mut sign = "";
            if exponent_src.starts_with(['+', '-']) {
                sign = exponent_src.get(..1).unwrap_or("");
                exponent_src = exponent_src.get(1..).unwrap_or("");
                exponent_len += 1;
            }
            let exponent = self.digits(exponent_src, 10)?;
            if exponent.is_empty() {
                return Err(self.malformed_number_err(
                    start,
                    len + exponent_len,
                    "an exponent with no digits",
                ));
            }
            text.push('e');
            text.push_str(sign);
            text.push_str(&exponent);
            len += exponent_len + digits_len(exponent_src, 10);
        }

        // Rust's float parsing rounds correctly, as ECMAScript requires.
        let value = text.parse::<f64>().unwrap_or(f64::NAN);
        Ok((value, len))
    }

    /// Digits of `radix` with `NumericLiteralSeparator`s, separators removed.
    /// A separator must sit between two digits.
    fn digits(&self, i: &'a str, radix: u32) -> Result<String, nom::Err<super::PError>> {
        let mut out = String::new();
        let mut previous_digit = false;
        for (index, ch) in i.char_indices() {
            if ch.is_digit(radix) {
                out.push(ch);
                previous_digit = true;
            } else if ch == '_' {
                let next_digit = i
                    .get(index + 1..)
                    .and_then(|t| t.chars().next())
                    .is_some_and(|n| n.is_digit(radix));
                if !previous_digit || !next_digit {
                    let at = self.offset(i) + index;
                    return Err(self.fatal(
                        ErrorCode::Syntax,
                        at,
                        at + 1,
                        "a separator `_` that is not between two digits",
                        "`_` in a number goes only between digits",
                        Some("write `1_000`, or drop the `_`".to_string()),
                    ));
                }
                previous_digit = false;
            } else {
                break;
            }
        }
        Ok(out)
    }

    /// E-SYNTAX for a malformed number.
    fn malformed_number<T>(&self, start: usize, len: usize, found: &str) -> PResult<'a, T> {
        Err(self.malformed_number_err(start, len, found))
    }

    /// E-SYNTAX for a malformed number, as an error value.
    fn malformed_number_err(
        &self,
        start: usize,
        len: usize,
        found: &str,
    ) -> nom::Err<super::PError> {
        self.fatal(
            ErrorCode::Syntax,
            start,
            start + len,
            found,
            "this is not a number literal",
            Some("write a number such as `42`, `3.5`, `1e3` or `0x1f`, with a space or operator after it".to_string()),
        )
    }

    /// `StringLiteral`, cooked. Returns the value and the end offset.
    pub(crate) fn string_literal(&self, i: &'a str) -> PResult<'a, (JsString, usize)> {
        let start = self.offset(i);
        let Some(quote) = i.chars().next().filter(|ch| *ch == '"' || *ch == '\'') else {
            return self.expected(i, "a string");
        };
        let mut units = Vec::new();
        let mut rest = i.get(1..).unwrap_or("");

        loop {
            let mut chars = rest.chars();
            match chars.next() {
                None => return self.unterminated_string(start),
                Some(ch) if ch == quote => {
                    rest = chars.as_str();
                    break;
                }
                Some('\n' | '\r') => return self.unterminated_string(start),
                Some('\\') => {
                    let (after, cooked) = self.escape_sequence(chars.as_str(), false)?;
                    units.extend(cooked);
                    rest = after;
                }
                Some(ch) => {
                    push_code_point(&mut units, u32::from(ch));
                    rest = chars.as_str();
                }
            }
        }

        let end = self.offset(rest);
        let (rest, ()) = self.ws(rest)?;
        Ok((rest, (JsString { units }, end)))
    }

    /// E-SYNTAX for a string that does not end on its line.
    fn unterminated_string<T>(&self, start: usize) -> PResult<'a, T> {
        let line_end = self
            .src
            .get(start..)
            .and_then(|t| t.find(is_line_terminator))
            .map_or(self.src.len(), |n| start + n);
        self.refuse(
            ErrorCode::Syntax,
            start,
            line_end,
            "a string that is not closed on its line",
            "a string ends with the quote it starts with, on the same line",
            Some(
                "close the string, or use a template literal (`…`) for text over several lines"
                    .to_string(),
            ),
        )
    }

    /// `EscapeSequence` and `LineContinuation` after a `\`, in a string or
    /// template. Returns the rest and the cooked code units (none for a line
    /// continuation). Legacy octal and invalid escapes are E-ESCAPE.
    pub(crate) fn escape_sequence(&self, i: &'a str, in_template: bool) -> PResult<'a, Vec<u16>> {
        let backslash = self.offset(i).saturating_sub(1);
        let mut chars = i.chars();
        let Some(ch) = chars.next() else {
            return self.unexpected(i, "an escape sequence");
        };
        let after = chars.as_str();
        let single = |unit: u16| Ok((after, vec![unit]));

        match ch {
            '\r' => {
                let rest = after.strip_prefix('\n').unwrap_or(after);
                Ok((rest, Vec::new()))
            }
            '\n' | '\u{2028}' | '\u{2029}' => Ok((after, Vec::new())),
            'b' => single(0x08),
            'f' => single(0x0C),
            'n' => single(0x0A),
            'r' => single(0x0D),
            't' => single(0x09),
            'v' => single(0x0B),
            '0' if !after.starts_with(|c: char| c.is_ascii_digit()) => single(0),
            '0'..='9' => {
                let found = if in_template {
                    format!("`\\{ch}` in a template")
                } else {
                    format!("`\\{ch}`, a legacy octal escape")
                };
                self.refuse(
                    ErrorCode::Escape,
                    backslash,
                    backslash + 2,
                    found,
                    "strict code has no octal escapes",
                    Some(
                        "write `\\x07` or `\\u0007` for a character code, or `\\0` alone for NUL"
                            .to_string(),
                    ),
                )
            }
            'x' => {
                let hex = after
                    .get(..2)
                    .filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
                match hex.and_then(|h| u16::from_str_radix(h, 16).ok()) {
                    Some(unit) => Ok((after.get(2..).unwrap_or(""), vec![unit])),
                    None => self.bad_escape(backslash, "`\\x` without two hex digits"),
                }
            }
            'u' => self.unicode_escape(after, backslash),
            ch => {
                let mut units = Vec::new();
                push_code_point(&mut units, u32::from(ch));
                Ok((after, units))
            }
        }
    }

    /// `UnicodeEscapeSequence` after `\u`.
    fn unicode_escape(&self, i: &'a str, backslash: usize) -> PResult<'a, Vec<u16>> {
        let mut units = Vec::new();
        if let Some(body) = i.strip_prefix('{') {
            let Some(close) = body.find('}') else {
                return self.bad_escape(backslash, "`\\u{` that is never closed");
            };
            let hex = body.get(..close).unwrap_or("");
            let valid = !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit());
            let value = u32::from_str_radix(hex.trim_start_matches('0'), 16)
                .ok()
                .or(valid.then_some(0));
            match value.filter(|cp| valid && *cp <= 0x10_FFFF) {
                Some(cp) => {
                    push_code_point(&mut units, cp);
                    Ok((body.get(close + 1..).unwrap_or(""), units))
                }
                None => {
                    self.bad_escape(backslash, "`\\u{…}` that is not a code point up to 10FFFF")
                }
            }
        } else {
            let hex = i
                .get(..4)
                .filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
            match hex.and_then(|h| u16::from_str_radix(h, 16).ok()) {
                Some(unit) => Ok((i.get(4..).unwrap_or(""), vec![unit])),
                None => self.bad_escape(backslash, "`\\u` without four hex digits"),
            }
        }
    }

    /// E-ESCAPE.
    fn bad_escape<T>(&self, backslash: usize, found: &str) -> PResult<'a, T> {
        self.refuse(
            ErrorCode::Escape,
            backslash,
            backslash + 2,
            found,
            "this is not a valid escape sequence",
            Some(
                "write `\\xHH`, `\\uHHHH` or `\\u{H…}` with hex digits, or `\\\\` for a backslash"
                    .to_string(),
            ),
        )
    }

    /// `TemplateLiteral` (`NoSubstitutionTemplate` or `SubstitutionTemplate`),
    /// cooked. Returns the literal and its end offset.
    pub(crate) fn template_literal(&self, i: &'a str) -> PResult<'a, (TemplateLiteral, usize)> {
        if !i.starts_with('`') {
            return self.expected(i, "a template");
        }
        let start = self.offset(i);
        let mut quasis = Vec::new();
        let mut expressions = Vec::new();
        let mut piece_start = start;
        let mut units = Vec::new();
        let mut rest = i.get(1..).unwrap_or("");

        loop {
            let mut chars = rest.chars();
            match chars.next() {
                None => {
                    return self.refuse(
                        ErrorCode::Syntax,
                        start,
                        start + 1,
                        "a template that is never closed",
                        "a template literal ends with a backtick",
                        Some("close the template with `".to_string()),
                    );
                }
                Some('`') => {
                    rest = chars.as_str();
                    let end = self.offset(rest);
                    quasis.push(TemplateElement {
                        cooked: JsString {
                            units: std::mem::take(&mut units),
                        },
                        span: self.span(piece_start, end),
                    });
                    let (rest, ()) = self.ws(rest)?;
                    return Ok((
                        rest,
                        (
                            TemplateLiteral {
                                quasis,
                                expressions,
                            },
                            end,
                        ),
                    ));
                }
                Some('$') if chars.as_str().starts_with('{') => {
                    let after = chars.as_str().get(1..).unwrap_or("");
                    quasis.push(TemplateElement {
                        cooked: JsString {
                            units: std::mem::take(&mut units),
                        },
                        span: self.span(piece_start, self.offset(after)),
                    });
                    let (after, ()) = self.ws(after)?;
                    let (after, expression) = cut(self.expression(after))?;
                    expressions.push(expression);
                    if !after.starts_with('}') {
                        return self.unexpected(after, "`}` to close the template substitution");
                    }
                    piece_start = self.offset(after);
                    rest = after.get(1..).unwrap_or("");
                }
                Some('\\') => {
                    let (after, cooked) = self.escape_sequence(chars.as_str(), true)?;
                    units.extend(cooked);
                    rest = after;
                }
                Some('\r') => {
                    // The cooked value reads CR and CRLF as LF.
                    units.push(0x0A);
                    let after = chars.as_str();
                    rest = after.strip_prefix('\n').unwrap_or(after);
                }
                Some(ch) => {
                    push_code_point(&mut units, u32::from(ch));
                    rest = chars.as_str();
                }
            }
        }
    }

    /// `RegularExpressionLiteral`: the body and flags, validated by an
    /// ECMAScript regular-expression parser. Returns `(pattern, flags, end)`.
    pub(crate) fn regular_expression_literal(
        &self,
        i: &'a str,
    ) -> PResult<'a, (String, String, usize)> {
        if !i.starts_with('/') {
            return self.expected(i, "a regular expression");
        }
        let start = self.offset(i);
        let body_src = i.get(1..).unwrap_or("");
        let mut in_class = false;
        let mut chars = body_src.char_indices();
        let body_len = loop {
            match chars.next() {
                None => return self.unterminated_regex(start),
                Some((_, ch)) if is_line_terminator(ch) => return self.unterminated_regex(start),
                Some((_, '\\')) => match chars.next() {
                    Some((_, ch)) if !is_line_terminator(ch) => {}
                    _ => return self.unterminated_regex(start),
                },
                Some((_, '[')) => in_class = true,
                Some((_, ']')) => in_class = false,
                Some((index, '/')) if !in_class => break index,
                Some(_) => {}
            }
        };
        let pattern = body_src.get(..body_len).unwrap_or("");
        let after_body = body_src.get(body_len + 1..).unwrap_or("");
        let flags_len = after_body
            .find(|c: char| !is_identifier_part(c))
            .unwrap_or(after_body.len());
        let flags = after_body.get(..flags_len).unwrap_or("");
        let end = start + 1 + body_len + 1 + flags_len;

        let mut seen = String::new();
        for flag in flags.chars() {
            if !"dgimsuvy".contains(flag) {
                return self.bad_regex(
                    start,
                    end,
                    format!("the flag `{flag}`, which regular expressions do not have"),
                );
            }
            if seen.contains(flag) {
                return self.bad_regex(start, end, format!("the flag `{flag}` written twice"));
            }
            seen.push(flag);
        }
        if seen.contains('u') && seen.contains('v') {
            return self.bad_regex(start, end, "both the `u` and `v` flags".to_string());
        }

        let parsed = regress::backends::try_parse(
            pattern.chars().map(u32::from),
            regress::Flags::from(flags),
        );
        if let Err(error) = parsed {
            return self.bad_regex(start, end, format!("an invalid pattern: {error}"));
        }

        let rest = after_body.get(flags_len..).unwrap_or("");
        let (rest, ()) = self.ws(rest)?;
        Ok((rest, (pattern.to_string(), flags.to_string(), end)))
    }

    /// E-REGEX for a literal that does not end on its line.
    fn unterminated_regex<T>(&self, start: usize) -> PResult<'a, T> {
        self.bad_regex(
            start,
            start + 1,
            "a regular expression that is not closed on its line".to_string(),
        )
    }

    /// E-REGEX.
    fn bad_regex<T>(&self, start: usize, end: usize, found: String) -> PResult<'a, T> {
        self.refuse(
            ErrorCode::Regex,
            start,
            end,
            found,
            "the pattern must be a valid ECMAScript regular expression, with at most one each of the flags d g i m s u v y and not both u and v",
            Some("fix the pattern, or build the regular expression in `module`".to_string()),
        )
    }
}

/// Length in bytes of the digits (with separators) at the start of `i`.
fn digits_len(i: &str, radix: u32) -> usize {
    i.find(|ch: char| !(ch.is_digit(radix) || ch == '_'))
        .unwrap_or(i.len())
}

/// The value of an integer written in `radix`, rounded to the nearest double
/// (ties to even) as ECMAScript requires.
fn integer_value(digits: &str, radix: u32) -> f64 {
    let bits_per_digit = match radix {
        16 => 4,
        8 => 3,
        _ => 1,
    };
    let mut bits: Vec<bool> = Vec::new();
    for ch in digits.chars() {
        let value = ch.to_digit(radix).unwrap_or(0);
        for shift in (0..bits_per_digit).rev() {
            bits.push((value >> shift) & 1 == 1);
        }
    }
    let first_one = bits.iter().position(|bit| *bit).unwrap_or(bits.len());
    let bits = bits.get(first_one..).unwrap_or(&[]);

    // Up to 127 significant bits fit a u128; past that, keep 127 bits and a
    // sticky bit for the rest, which rounds the same way, then scale.
    let kept = bits.len().min(127);
    let mut mantissa: u128 = 0;
    for bit in bits.iter().take(kept) {
        mantissa = (mantissa << 1) | u128::from(*bit);
    }
    let dropped = bits.len() - kept;
    if dropped > 0 && bits.iter().skip(kept).any(|bit| *bit) {
        mantissa |= 1;
    }
    let value = mantissa as f64;
    if dropped == 0 {
        value
    } else {
        let exponent = i32::try_from(dropped).unwrap_or(i32::MAX);
        value * 2f64.powi(exponent)
    }
}
