//! Literal and type productions (sections 2.1 and 2.5).

use super::generator::Generator;
use super::token::TokenKind;

/// Type names besides the vocabulary.
const TYPE_NAMES: [&str; 12] = [
    "Task",
    "Document",
    "Channel",
    "Date",
    "Record",
    "Map",
    "Array",
    "ReadonlyArray",
    "Promise",
    "AsyncIterable",
    "Macro",
    "SimilarTask",
];

const PREDEFINED_TYPES: [&str; 10] = [
    "any",
    "unknown",
    "number",
    "boolean",
    "string",
    "void",
    "null",
    "undefined",
    "never",
    "object",
];

/// Patterns valid in every flag combination, for ECMAScript and `regress`.
const REGEX_PATTERNS: [&str; 18] = [
    "a",
    "ab+c",
    "^[a-z]+$",
    "\\d{2,4}",
    "(foo|bar)",
    "\\s*",
    "[^\\/]+",
    "x?y*",
    "(?:a)b",
    "\\bword\\b",
    "[.]",
    "\\.",
    "(?<name>\\w+)",
    "a{3}",
    "[0-9]",
    "^$",
    "\\w+@\\w+",
    "[\\]]",
];

/// Characters for string, template and comment text: printable ASCII but
/// quotes, backslash, backtick and `$` (added back by escapes).
const TEXT_CHARS: &[u8] =
    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 !#%&()*+,-./:;<=>?@[]^_{|}~";

const STRING_ESCAPES: [&str; 14] = [
    "\\n",
    "\\t",
    "\\r",
    "\\\\",
    "\\'",
    "\\\"",
    "\\0x",
    "\\x41",
    "\\u0041",
    "\\u{1F600}",
    "\\b",
    "\\v",
    "\\q",
    "\\\n",
];

const TEMPLATE_ESCAPES: [&str; 6] = ["\\n", "\\`", "\\$", "\\\\", "\\u0041", "\\t"];

impl Generator<'_, '_> {
    // ---- literals ----

    pub(super) fn numeric_literal(&mut self) {
        let text = match self.pick(8) {
            0 => format!("{}", self.pick(10)),
            1 => self.digits(true),
            2 => format!("{}.{}", self.digits(false), self.pick(100)),
            3 => format!("{}.", self.digits(false)),
            4 => format!(".{}", self.pick(1000)),
            5 => {
                let sign = ["", "+", "-"];
                let index = self.pick(sign.len());
                let marker = if self.chance(128) { "e" } else { "E" };
                format!(
                    "{}{marker}{}{}",
                    self.digits(false),
                    sign.get(index).copied().unwrap_or(""),
                    self.pick(30)
                )
            }
            6 => {
                let prefixes = ["0x", "0X", "0o", "0O", "0b", "0B"];
                let index = self.pick(prefixes.len());
                let prefix = prefixes.get(index).copied().unwrap_or("0x");
                let alphabet: &[u8] = match prefix {
                    "0x" | "0X" => b"0123456789abcdefABCDEF",
                    "0o" | "0O" => b"01234567",
                    _ => b"01",
                };
                let mut text = prefix.to_string();
                let count = 1 + self.pick(4);

                for position in 0..count {
                    if position > 0 && self.chance(20) {
                        text.push('_');
                    }

                    let digit = alphabet
                        .get(self.pick(alphabet.len()))
                        .copied()
                        .unwrap_or(b'0');
                    text.push(char::from(digit));
                }

                text
            }
            _ => format!("{}", u32::from(self.byte()) * 1000 + u32::from(self.byte())),
        };

        self.push(text, TokenKind::Number);
    }

    /// A decimal integer without a leading zero, maybe with `_` separators.
    pub(super) fn digits(&mut self, separators: bool) -> String {
        let mut text = format!("{}", 1 + self.pick(9));
        let count = self.pick(5);

        for _ in 0..count {
            if separators && self.chance(40) {
                text.push('_');
            }

            text.push(char::from(b'0' + u8::try_from(self.pick(10)).unwrap_or(0)));
        }

        text
    }

    pub(super) fn string_literal(&mut self) {
        let quote = if self.chance(128) { '\'' } else { '"' };
        let text = self.string_text(quote);
        self.push(format!("{quote}{text}{quote}"), TokenKind::Str);
    }

    /// String contents for `quote`. Never `--` or `<!` (so the source never
    /// holds `-->` or `<!--`).
    pub(super) fn string_text(&mut self, quote: char) -> String {
        let mut text = String::new();
        let count = self.pick(12);

        for _ in 0..count {
            if self.chance(30) {
                let index = self.pick(STRING_ESCAPES.len());
                let escape = STRING_ESCAPES.get(index).copied().unwrap_or("\\n");

                // The other quote needs no escape, but an escaped one is fine.
                if escape == "\\'" && quote == '"' || escape == "\\\"" && quote == '\'' {
                    text.push_str("\\\\");
                } else {
                    text.push_str(escape);
                }
            } else {
                self.push_text_char(&mut text);
            }
        }

        text
    }

    /// Template text: no backtick, backslash or `$` except as escapes.
    pub(super) fn template_text(&mut self) -> String {
        let mut text = String::new();
        let count = self.pick(10);

        for _ in 0..count {
            match self.weighted(&[10, 2, 1]) {
                1 => {
                    let index = self.pick(TEMPLATE_ESCAPES.len());
                    text.push_str(TEMPLATE_ESCAPES.get(index).copied().unwrap_or("\\n"));
                }
                2 => text.push('\n'),
                _ => self.push_text_char(&mut text),
            }
        }

        text
    }

    pub(super) fn push_text_char(&mut self, text: &mut String) {
        let index = self.pick(TEXT_CHARS.len());
        let mut c = char::from(TEXT_CHARS.get(index).copied().unwrap_or(b'a'));
        let last = text.chars().last();

        if (c == '-' && last == Some('-')) || (c == '!' && last == Some('<')) {
            c = '_';
        }

        text.push(c);
    }

    /// `/pattern/flags`: at most one of each flag, not both `u` and `v`.
    pub(super) fn regex_literal(&mut self) {
        let index = self.pick(REGEX_PATTERNS.len());
        let pattern = REGEX_PATTERNS.get(index).copied().unwrap_or("a");
        let mut flags = String::new();

        for flag in ['d', 'g', 'i', 'm', 's', 'u', 'v', 'y'] {
            let conflicts = flag == 'v' && flags.contains('u');

            if !conflicts && self.chance(if flag == 'v' { 12 } else { 40 }) {
                flags.push(flag);
            }
        }

        self.push(format!("/{pattern}/{flags}"), TokenKind::Regex);
    }

    // ---- types ----

    /// A `Type` written in type position.
    pub(super) fn type_annotation_type(&mut self) {
        let outer = self.in_type;
        self.in_type = true;
        self.depth += 1;
        self.union_type();
        self.depth -= 1;
        self.in_type = outer;
    }

    /// `A | B | C` (no leading `|`).
    pub(super) fn union_type(&mut self) {
        self.primary_type();
        let mut count = 1;

        while self.more(count, 3) && self.chance(50) {
            self.punct("|");
            self.primary_type();
            count += 1;
        }
    }

    pub(super) fn primary_type(&mut self) {
        if self.exhausted() {
            self.predefined_type();
            return;
        }

        self.depth += 1;

        match self.weighted(&[4, 6, 2, 1, 1, 1, 1]) {
            1 => self.type_reference(),
            2 => {
                // `T[]`: the element is a primary type; no line break before `[`.
                self.primary_type();
                self.glue();
                self.punct("[");
                self.punct("]");
            }
            3 => {
                self.punct("[");
                let mut count = 0;

                while self.more(count, 3) {
                    if count > 0 {
                        self.punct(",");
                    }

                    self.union_type();
                    count += 1;
                }

                self.punct("]");
            }
            4 => self.object_type(),
            5 => match self.pick(4) {
                0 => self.string_literal(),
                1 => self.numeric_literal(),
                2 => {
                    self.punct("-");
                    self.numeric_literal();
                }
                _ => {
                    let text = if self.chance(128) { "true" } else { "false" };
                    self.word(text);
                }
            },
            6 => {
                self.punct("(");
                self.union_type();
                self.punct(")");
            }
            _ => self.predefined_type(),
        }

        self.depth -= 1;
    }

    pub(super) fn predefined_type(&mut self) {
        let index = self.pick(PREDEFINED_TYPES.len());
        self.word(PREDEFINED_TYPES.get(index).copied().unwrap_or("string"));
    }

    /// `Name` or `Name<A, B>` (no line break before `<`).
    pub(super) fn type_reference(&mut self) {
        let vocabulary = &self.config.vocabulary.types;
        let name = if !vocabulary.is_empty() && self.chance(140) {
            let index = self.pick(vocabulary.len());
            vocabulary.get(index).cloned()
        } else {
            None
        };
        let name = name.unwrap_or_else(|| {
            let index = self.pick(TYPE_NAMES.len());
            TYPE_NAMES.get(index).copied().unwrap_or("Task").to_string()
        });
        self.word(&name);

        if self.chance(70) && !self.exhausted() {
            self.type_arguments();
        }
    }

    /// `<A, B>`, glued to what it follows.
    pub(super) fn type_arguments(&mut self) {
        let outer = self.in_type;
        self.in_type = true;
        self.glue();
        self.punct("<");
        self.union_type();

        if self.chance(60) {
            self.punct(",");
            self.union_type();
        }

        self.punct(">");
        self.in_type = outer;
    }

    /// `{ a: A; 'b'?: B, 1: C }`.
    pub(super) fn object_type(&mut self) {
        self.punct("{");
        let mut count = 0;

        while self.more(count, 3) {
            if count > 0 {
                let text = if self.chance(128) { ";" } else { "," };
                self.punct(text);
            }

            self.property_key_name();

            if self.chance(60) {
                self.punct("?");
            }

            self.punct(":");
            self.union_type();
            count += 1;
        }

        if count > 0 && self.chance(60) {
            let text = if self.chance(128) { ";" } else { "," };
            self.punct(text);
        }

        self.punct("}");
    }
}
