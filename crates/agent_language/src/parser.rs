//! The parser: section 2 of `docs/design/agent-language.md`, scannerless over
//! `&str` with `nom` (2.7).
//!
//! There is one method per grammar production, named after it in snake case
//! (`lexical_declaration`, `assignment_expression`, `type_annotation`, …), so
//! the code reads like the grammar; [`PRODUCTIONS`] lists them. The binary
//! operator levels are one precedence-climbing loop over [`BINARY_LEVELS`].
//! Refusal productions recognize removed constructs by their first tokens
//! and return their own error code, so removed syntax never reads as an
//! unexpected token.
//!
//! Every terminal is `token(p)`: `p` followed by [`Parser::ws`], which skips
//! white space and comments and records whether it crossed a line terminator
//! (G2) and where the previous token ended (G1 positions). Keywords commit
//! with `cut`: an error after one is reported there instead of backtracking.

mod brackets;
mod expressions;
mod lexical;
mod patterns;
mod statements;
mod types;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use nom::error::{ErrorKind, ParseError};

use crate::ast::Module;
use crate::diagnostic::{Diagnostic, ErrorCode, LineIndex, Span};

pub use expressions::BINARY_LEVELS;
pub(crate) use expressions::is_banned;

/// Every grammar production that has its own parsing function, by the
/// function's name. The coverage test checks that each has a test.
pub const PRODUCTIONS: &[&str] = &[
    // 2.1 Lexical grammar
    "ws",
    "punctuator",
    "identifier_name",
    "numeric_literal",
    "string_literal",
    "escape_sequence",
    "template_literal",
    "regular_expression_literal",
    // 2.2 Program
    "module",
    "module_item",
    "export_declaration",
    // 2.3 Statements and declarations
    "statement_list_item",
    "statement",
    "block",
    "empty_statement",
    "expression_statement",
    "if_statement",
    "iteration_statement",
    "for_statement",
    "while_statement",
    "continue_statement",
    "break_statement",
    "return_statement",
    "throw_statement",
    "try_statement",
    "catch",
    "catch_parameter",
    "lexical_declaration",
    "lexical_binding",
    "binding_identifier",
    "binding_pattern",
    "object_binding_pattern",
    "array_binding_pattern",
    "binding_property",
    "binding_element",
    "literal_property_name",
    "initializer",
    "function_declaration",
    "formal_parameters",
    "formal_parameter",
    "arrow_function",
    "arrow_parameters",
    "concise_body",
    // 2.4 Expressions
    "expression",
    "assignment_expression",
    "conditional_expression",
    "binary_expression",
    "unary_expression",
    "update_expression",
    "left_hand_side_expression",
    "new_expression",
    "arguments",
    "primary_expression",
    "parenthesized_expression",
    "array_literal",
    "object_literal",
    "property_definition",
    // 2.5 Types
    "type_annotation",
    "union_type",
    "primary_type",
    "type_arguments",
    "object_type",
    "property_signature",
    "tuple_type",
];

/// The deepest nesting of expressions, statements, patterns and types the
/// parser accepts. Deeper input is refused with E-DEPTH instead of
/// overflowing the stack.
pub const MAX_DEPTH: u32 = 256;

/// How many other missing `;` positions one E-SEMI lists.
const MAX_LISTED_SEMICOLONS: usize = 20;

/// Why a production did not match.
#[derive(Debug)]
pub(crate) enum PError {
    /// The production does not apply here; the caller may try another.
    /// `rest_len` locates the failure as the length of the unparsed rest.
    Backtrack {
        /// Length of the input left when it failed.
        rest_len: usize,
        /// What was expected there, for E-SYNTAX.
        expected: &'static str,
    },
    /// A diagnostic: the program is refused.
    Fatal(Box<Diagnostic>),
}

impl<'a> ParseError<&'a str> for PError {
    fn from_error_kind(input: &'a str, _kind: ErrorKind) -> Self {
        Self::Backtrack {
            rest_len: input.len(),
            expected: "something else",
        }
    }

    fn append(_input: &'a str, _kind: ErrorKind, other: Self) -> Self {
        other
    }

    fn or(self, other: Self) -> Self {
        // Keep the error that got furthest.
        match (&self, &other) {
            (
                Self::Backtrack { rest_len: mine, .. },
                Self::Backtrack {
                    rest_len: theirs, ..
                },
            ) if mine < theirs => self,
            _ => other,
        }
    }
}

/// nom's `cut` applied to a result: a production that does not match
/// after a committing token is an error there, not a reason to backtrack.
/// (A plain function instead of the combinator keeps the recursion one
/// stack frame shallower per level.)
pub(crate) fn cut<T>(result: Result<T, nom::Err<PError>>) -> Result<T, nom::Err<PError>> {
    result.map_err(|error| match error {
        nom::Err::Error(error) => nom::Err::Failure(error),
        other => other,
    })
}

/// A parsing result over the rest of the source.
pub(crate) type PResult<'a, T> = nom::IResult<&'a str, T, PError>;

/// The gap of white space and comments before a token.
#[derive(Debug, Clone, Copy)]
struct Gap {
    /// Where the gap starts: the end of the previous token.
    start: usize,
    /// Whether the gap holds a line terminator.
    newline: bool,
}

/// Parsing state shared by the productions. Everything recorded here is a
/// function of a source position, so backtracking cannot leave it wrong.
pub(crate) struct Parser<'a> {
    /// The whole source.
    src: &'a str,
    /// Offsets to lines and columns.
    lines: LineIndex,
    /// The gap before each token, by the token's offset.
    gaps: RefCell<HashMap<usize, Gap>>,
    /// Current nesting depth.
    depth: Cell<u32>,
    /// Offsets where a `;` is missing (G1), collected to report together.
    missing_semicolons: RefCell<Vec<usize>>,
    /// Those of `missing_semicolons` that follow `return` with the value on
    /// the next line (G2), which get their own wording.
    return_breaks: RefCell<Vec<usize>>,
    /// For each `(` scanned so far, the offset of its `)` (`None`: no match
    /// found), so arrow parameters are told from expressions in one pass.
    paren_matches: RefCell<HashMap<usize, Option<usize>>>,
}

/// Decrements the nesting depth when a production returns.
pub(crate) struct DepthGuard<'p> {
    /// The parser's depth counter.
    depth: &'p Cell<u32>,
}

impl Drop for DepthGuard<'_> {
    fn drop(&mut self) {
        self.depth.set(self.depth.get().saturating_sub(1));
    }
}

/// How the bracket scan reads the `(` at byte `open` of `src`: the offset of
/// its `)` and whether `=>` follows it (`None`: no matching `)` found). For
/// tests that cross-check the scan against the parser's tree.
#[doc(hidden)]
pub fn scan_parenthesis(src: &str, open: usize) -> Option<(usize, bool)> {
    let parser = Parser::new(src);
    let arrow = parser.after_matching_paren(open) == brackets::AfterParen::Arrow;
    let close = parser
        .paren_matches
        .borrow()
        .get(&open)
        .copied()
        .flatten()?;
    Some((close, arrow))
}

/// Parses `src` into a tree, or returns the first error (all missing
/// semicolons together). Static rules are not checked here.
pub(crate) fn parse_tree(src: &str) -> Result<Module, Diagnostic> {
    let parser = Parser::new(src);
    let result = parser.module(src);

    let missing = parser.missing_semicolons.borrow().clone();
    if !missing.is_empty() {
        return Err(parser.missing_semicolon_diagnostic(&missing));
    }

    match result {
        Ok((_, module)) => Ok(module),
        Err(nom::Err::Error(error) | nom::Err::Failure(error)) => Err(parser.diagnostic_of(error)),
        Err(nom::Err::Incomplete(_)) => Err(parser.syntax_error(src.len(), "more input")),
    }
}

impl<'a> Parser<'a> {
    /// A parser for `src`.
    fn new(src: &'a str) -> Self {
        Self {
            src,
            lines: LineIndex::new(src),
            gaps: RefCell::new(HashMap::new()),
            depth: Cell::new(0),
            missing_semicolons: RefCell::new(Vec::new()),
            return_breaks: RefCell::new(Vec::new()),
            paren_matches: RefCell::new(HashMap::new()),
        }
    }

    /// The byte offset of the rest `i`.
    pub(crate) fn offset(&self, i: &str) -> usize {
        self.src.len().saturating_sub(i.len())
    }

    /// A span between two offsets.
    pub(crate) fn span(&self, start: usize, end: usize) -> Span {
        self.lines.span(start, end)
    }

    /// The source text between two offsets.
    pub(crate) fn text(&self, start: usize, end: usize) -> &'a str {
        self.src.get(start..end).unwrap_or("")
    }

    /// The end of the token before the one at `offset`.
    pub(crate) fn previous_end(&self, offset: usize) -> usize {
        self.gaps
            .borrow()
            .get(&offset)
            .map_or(offset, |gap| gap.start)
    }

    /// Whether a line terminator separates the token at `offset` from the
    /// one before it.
    pub(crate) fn newline_before(&self, offset: usize) -> bool {
        self.gaps
            .borrow()
            .get(&offset)
            .is_some_and(|gap| gap.newline)
    }

    /// Whether the token at `offset` directly follows the previous one, with
    /// no white space or comment between.
    pub(crate) fn adjacent(&self, offset: usize) -> bool {
        self.previous_end(offset) == offset
    }

    /// Records the gap that ends at `end`.
    fn record_gap(&self, start: usize, end: usize, newline: bool) {
        self.gaps.borrow_mut().insert(end, Gap { start, newline });
    }

    /// Enters one level of nesting, or refuses the program with E-DEPTH.
    pub(crate) fn enter(&self, i: &'a str) -> Result<DepthGuard<'_>, nom::Err<PError>> {
        let depth = self.depth.get() + 1;
        if depth > MAX_DEPTH {
            let at = self.offset(i);
            return Err(self.fatal(
                ErrorCode::Depth,
                at,
                at + 1,
                "code nested more deeply than the checker reads",
                format!("expressions, statements, patterns and types may nest at most {MAX_DEPTH} levels deep"),
                Some("split it into smaller statements or helper functions".to_string()),
            ));
        }
        self.depth.set(depth);
        Ok(DepthGuard { depth: &self.depth })
    }

    /// Whether `extra` more levels would pass the depth limit (for loops that
    /// build left-nested trees without recursing).
    pub(crate) fn check_chain(&self, i: &'a str, extra: u32) -> Result<(), nom::Err<PError>> {
        if self.depth.get().saturating_add(extra) > MAX_DEPTH {
            let at = self.offset(i);
            return Err(self.fatal(
                ErrorCode::Depth,
                at,
                at + 1,
                "a chain of operators or member accesses longer than the checker reads",
                format!("expressions may nest at most {MAX_DEPTH} levels deep"),
                Some("split it into smaller statements or helper functions".to_string()),
            ));
        }
        Ok(())
    }

    /// A refusal: the diagnostic as a `cut` failure.
    pub(crate) fn fatal(
        &self,
        code: ErrorCode,
        start: usize,
        end: usize,
        found: impl Into<String>,
        why: impl Into<String>,
        write: Option<String>,
    ) -> nom::Err<PError> {
        let end = end.min(self.src.len()).max(start);
        nom::Err::Failure(PError::Fatal(Box::new(Diagnostic::new(
            code,
            self.span(start, end),
            found,
            why,
            write,
        ))))
    }

    /// [`Parser::fatal`] as a result.
    pub(crate) fn refuse<T>(
        &self,
        code: ErrorCode,
        start: usize,
        end: usize,
        found: impl Into<String>,
        why: impl Into<String>,
        write: impl Into<Option<String>>,
    ) -> PResult<'a, T> {
        Err(self.fatal(code, start, end, found, why, write.into()))
    }

    /// A removed construct: "it is not part of this language".
    pub(crate) fn removed<T>(
        &self,
        code: ErrorCode,
        start: usize,
        end: usize,
        found: impl Into<String>,
        write: &str,
    ) -> PResult<'a, T> {
        self.refuse(
            code,
            start,
            end,
            found,
            "it is not part of this language",
            Some(write.to_string()),
        )
    }

    /// A backtracking failure at `i`.
    pub(crate) fn expected<T>(&self, i: &'a str, expected: &'static str) -> PResult<'a, T> {
        Err(nom::Err::Error(PError::Backtrack {
            rest_len: i.len(),
            expected,
        }))
    }

    /// Records a missing `;` at `offset` (G1).
    pub(crate) fn record_missing_semicolon(&self, offset: usize) {
        let mut missing = self.missing_semicolons.borrow_mut();
        if !missing.contains(&offset) {
            missing.push(offset);
        }
    }

    /// Records a missing `;` right after `return` whose value is on the next
    /// line (G2).
    pub(crate) fn record_return_break(&self, offset: usize) {
        self.record_missing_semicolon(offset);
        self.return_breaks.borrow_mut().push(offset);
    }

    /// One E-SEMI listing every missing `;`.
    fn missing_semicolon_diagnostic(&self, missing: &[usize]) -> Diagnostic {
        let mut sorted = missing.to_vec();
        sorted.sort_unstable();
        let first = sorted.first().copied().unwrap_or(0);

        let others: Vec<String> = sorted
            .iter()
            .skip(1)
            .map(|offset| {
                let (line, col) = self.lines.position(*offset);
                format!("{line}:{col}")
            })
            .collect();
        let found = if others.is_empty() {
            "the statement ends without `;`".to_string()
        } else if others.len() > MAX_LISTED_SEMICOLONS {
            let more = others.len() - MAX_LISTED_SEMICOLONS;
            let listed = others
                .get(..MAX_LISTED_SEMICOLONS)
                .unwrap_or(&[])
                .join(", ");
            format!("the statement ends without `;` (also at {listed} and {more} more)")
        } else {
            format!(
                "the statement ends without `;` (also at {})",
                others.join(", ")
            )
        };
        let write = if others.is_empty() {
            "add `;` at the end of the statement"
        } else {
            "add `;` at each place listed"
        };
        if self.return_breaks.borrow().contains(&first) {
            let found = found.replace(
                "the statement ends without `;`",
                "a line break after `return`, where JavaScript ends the statement and returns nothing",
            );
            return Diagnostic::new(
                ErrorCode::Semi,
                self.span(first, first),
                found,
                "a line break after `return` ends the statement, so the value on the next line is never returned",
                Some("put the value on the line of `return`: `return { … };`".to_string()),
            );
        }

        Diagnostic::new(
            ErrorCode::Semi,
            self.span(first, first),
            found,
            "statements must end with `;` so that line breaks never change what the program means",
            Some(write.to_string()),
        )
    }

    /// Turns a parse failure into its diagnostic.
    fn diagnostic_of(&self, error: PError) -> Diagnostic {
        match error {
            PError::Fatal(diagnostic) => *diagnostic,
            PError::Backtrack { rest_len, expected } => {
                self.syntax_error(self.src.len().saturating_sub(rest_len), expected)
            }
        }
    }

    /// E-SYNTAX at `offset`: an unexpected token.
    pub(crate) fn syntax_error(&self, offset: usize, expected: &str) -> Diagnostic {
        let (found, end) = self.describe_token(offset);
        Diagnostic::new(
            ErrorCode::Syntax,
            self.span(offset, end),
            found,
            format!("expected {expected} here"),
            None,
        )
    }

    /// E-SYNTAX as a failure.
    pub(crate) fn unexpected<T>(&self, i: &'a str, expected: &str) -> PResult<'a, T> {
        Err(nom::Err::Failure(PError::Fatal(Box::new(
            self.syntax_error(self.offset(i), expected),
        ))))
    }

    /// Words for the token at `offset`, and where it ends.
    pub(crate) fn describe_token(&self, offset: usize) -> (String, usize) {
        let rest = self.src.get(offset..).unwrap_or("");
        if rest.is_empty() {
            return ("the end of the program".to_string(), offset);
        }
        if let Some(word) = lexical::peek_identifier_name(rest) {
            return (format!("`{word}`"), offset + word.len());
        }
        if let Some(punct) = lexical::lex_punctuator(rest) {
            return (format!("`{punct}`"), offset + punct.len());
        }
        let width = rest.chars().next().map_or(1, char::len_utf8);
        (
            format!("`{}`", self.text(offset, offset + width)),
            offset + width,
        )
    }
}
