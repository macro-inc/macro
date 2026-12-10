//! Tokens of a generated program and how they are laid out as text.
//!
//! The generator emits tokens, not text, so that one program can be rendered
//! with different spacing, line breaks and comments (every rendering must read
//! as the same tree), and so that mutations can work one token at a time.

use arbitrary::Unstructured;

/// What a token is, as far as layout and mutation need to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A keyword, identifier or property name.
    Word,
    /// A numeric literal (a following `.` needs a space).
    Number,
    /// A string literal.
    Str,
    /// A regular expression literal.
    Regex,
    /// A whole template without substitutions, or a template head (ends in `${`).
    TemplateStart,
    /// A template middle (`}…${`).
    TemplateMiddle,
    /// A template tail (`}…` and the closing backtick).
    TemplateTail,
    /// A binary `<` comparison (G4 tracks it).
    BinaryLess,
    /// A binary `>` comparison (G4 tracks it).
    BinaryGreater,
    /// Any other punctuator.
    Punct,
}

/// One token of a generated program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// The token's source text.
    pub text: String,
    /// What it is.
    pub kind: TokenKind,
    /// Whether a line terminator may come before it (false at the G2 spots).
    pub break_before: bool,
    /// The first token of a statement inside a function body.
    pub statement_start: bool,
    /// A whole primary expression (a name or a literal) in expression position.
    pub primary: bool,
    /// Inside a type (G4 does not apply).
    pub in_type: bool,
}

impl Token {
    pub(crate) fn new(text: impl Into<String>, kind: TokenKind) -> Token {
        Token {
            text: text.into(),
            kind,
            break_before: true,
            statement_start: false,
            primary: false,
            in_type: false,
        }
    }
}

/// How tokens are separated when a program is rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// One space between tokens only where the lexer needs it.
    Compact,
    /// Indented, one statement per line.
    Pretty,
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

fn is_operator_char(c: char) -> bool {
    "+-*/%<>=!&|?.:~^".contains(c)
}

/// Whether two adjacent tokens would lex differently without a space between
/// them: two word characters merge, two operator characters may form a longer
/// punctuator, a comment, or the `-->`/`<!--` sequences, and `1.x` reads `1.`.
pub(crate) fn needs_space(previous: &Token, next: &Token) -> bool {
    let (Some(last), Some(first)) = (previous.text.chars().last(), next.text.chars().next()) else {
        return false;
    };

    if is_word_char(last) && is_word_char(first) {
        return true;
    }

    // `1.` then `x` reads `1.x`; `/a/` then `in` reads flags `in`.
    let literal_end = matches!(previous.kind, TokenKind::Number | TokenKind::Regex);

    if literal_end && (is_word_char(first) || first == '.') {
        return true;
    }

    is_operator_char(last) && is_operator_char(first)
}

/// Whether the token closes and opens a bracket level for G4.
enum Bracket {
    Open,
    /// A template middle: closes one substitution and opens the next.
    Reopen,
    Close,
    Reset,
    None,
}

fn bracket(token: &Token) -> Bracket {
    match token.kind {
        TokenKind::TemplateStart if token.text.ends_with("${") => Bracket::Open,
        TokenKind::TemplateMiddle => Bracket::Reopen,
        TokenKind::TemplateTail => Bracket::Close,
        TokenKind::Punct => match token.text.as_str() {
            "(" | "[" | "{" => Bracket::Open,
            ")" | "]" | "}" => Bracket::Close,
            ";" | "&&" | "||" | "??" => Bracket::Reset,
            _ => Bracket::None,
        },
        _ => Bracket::None,
    }
}

/// G4: a binary `<` may not be followed by a binary `>` unless `&&`, `||` or
/// `??` at the `<`'s own bracket level (or a statement end) comes between them.
/// The `<` stays pending inside brackets opened after it, `(`, `[`, `{` and
/// each `${…}` substitution (TypeScript reads `a < (b > (c))` as type
/// arguments with a missing `)`); each substitution is its own level. The
/// generator picks comparisons freely and this pass turns every `>` that would
/// break the rule into `>=`, which never closes type arguments.
pub(crate) fn enforce_angle_rule(tokens: &mut [Token]) {
    let mut levels: Vec<bool> = vec![false];

    for token in tokens.iter_mut() {
        if token.in_type {
            continue;
        }

        match bracket(token) {
            Bracket::Open => levels.push(false),
            Bracket::Reopen => {
                levels.pop();
                levels.push(false);
            }
            Bracket::Close => {
                levels.pop();

                if levels.is_empty() {
                    levels.push(false);
                }
            }
            Bracket::Reset => {
                if let Some(level) = levels.last_mut() {
                    *level = false;
                }
            }
            Bracket::None => {}
        }

        match token.kind {
            TokenKind::BinaryLess => {
                if let Some(level) = levels.last_mut() {
                    *level = true;
                }
            }
            TokenKind::BinaryGreater if levels.contains(&true) => {
                token.text = ">=".to_string();
            }
            _ => {}
        }
    }
}

/// Renders tokens with a fixed layout.
pub(crate) fn render(tokens: &[Token], layout: Layout) -> String {
    let mut out = String::new();
    let mut indent: usize = 0;
    let mut previous: Option<&Token> = None;

    for token in tokens {
        if layout == Layout::Pretty && token.text == "}" && token.kind == TokenKind::Punct {
            indent = indent.saturating_sub(1);
        }

        if let Some(previous) = previous {
            let line_end = layout == Layout::Pretty
                && token.break_before
                && previous.kind == TokenKind::Punct
                && (previous.text == ";" || previous.text == "{" || previous.text == "}")
                && token.text != ";"
                && token.text != ")"
                && token.text != ",";

            if line_end {
                out.push('\n');
                out.push_str(&"  ".repeat(indent));
            } else if needs_space(previous, token)
                || (layout == Layout::Pretty && wants_space(previous, token))
            {
                out.push(' ');
            }
        }

        out.push_str(&token.text);

        if layout == Layout::Pretty && token.text == "{" && token.kind == TokenKind::Punct {
            indent += 1;
        }

        previous = Some(token);
    }

    out.push('\n');
    out
}

/// Readability spaces for the pretty layout (never needed for lexing).
fn wants_space(previous: &Token, next: &Token) -> bool {
    let tight_after = ["(", "[", ".", "?.", "...", "!"];
    let tight_before = [")", "]", ",", ";", ".", "?.", "(", "[", ":"];

    if previous.kind == TokenKind::Punct && tight_after.contains(&previous.text.as_str()) {
        return previous.text == "!" && next.kind == TokenKind::Word && !previous.primary;
    }

    !(next.kind == TokenKind::Punct && tight_before.contains(&next.text.as_str())
        || next.kind == TokenKind::Punct && next.text == "!" && !next.break_before)
}

/// Text that may separate two tokens: whitespace, line breaks and comments.
/// Comments never contain `*/`, a line terminator (for `//`), `-->` or `<!--`.
const SEPARATORS: [&str; 12] = [
    " ",
    "  ",
    "\t",
    " /* note */ ",
    " /**/",
    "\n",
    "\r\n",
    "\n\n    ",
    "\r",
    " // note\n",
    "\n  /* a\n  b */\n",
    "  // x = 1;\n",
];

/// How many entries of `SEPARATORS` contain no line terminator.
const SAME_LINE_SEPARATORS: usize = 5;

/// Renders tokens with spacing, line breaks and comments chosen by `u`. Line
/// breaks and `//` comments go only where `break_before` allows them.
pub(crate) fn render_random(tokens: &[Token], u: &mut Unstructured<'_>) -> String {
    let mut out = String::new();
    let mut previous: Option<&Token> = None;

    for token in tokens {
        if let Some(previous) = previous {
            let byte = u.arbitrary::<u8>().unwrap_or(0);
            let limit = if token.break_before {
                SEPARATORS.len()
            } else {
                SAME_LINE_SEPARATORS
            };

            // Most gaps stay minimal; a quarter get a separator from the list.
            if byte >= 192 {
                let index = usize::from(byte - 192) % limit;
                out.push_str(SEPARATORS.get(index).copied().unwrap_or(" "));
            } else if needs_space(previous, token) {
                out.push(' ');
            }
        }

        out.push_str(&token.text);
        previous = Some(token);
    }

    out.push('\n');
    out
}
