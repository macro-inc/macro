//! Diagnostics: the one error type of the parser, the static rules and the
//! analyzer, rendered in the five-part format of section 7 of
//! `docs/design/agent-language.md`.

use std::fmt;

/// Every error code a program can be refused with.
///
/// Section 7 of the language spec defines most of them; the others are listed
/// at the end of the enum with the rule they report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ErrorCode {
    /// G1: a statement without its `;`.
    Semi,
    /// An `import` declaration or `import(…)`.
    Import,
    /// S1: a name that is not declared, or not available.
    Name,
    /// G5 / K-CTX: `main` and its parameter.
    Context,
    /// K-SDKPROP: an SDK method read without being called.
    Uncalled,
    /// K-SDKPROP / K-INDEX: `[…]` on an SDK object.
    Index,
    /// K-SDKPROP: an internal SDK member.
    Hidden,
    /// No such member.
    NoMember,
    /// K-PENDING / K-ASSIGN: a value of the wrong kind for a binding.
    Kind,
    /// K-CALL: an argument that does not fit its parameter.
    Arg,
    /// A join that does not exist: two kinds where one is needed.
    Mixed,
    /// K-INDEX: a computed key that is not a number.
    Key,
    /// K-RAW: a field named like a built-in method used as a value.
    Raw,
    /// K-RESULT: main's return value.
    Result,
    /// K-MODULE: something other than data sent to the module.
    ModuleArg,
    /// K-NOFN: a function used as a value.
    Fn,
    /// K-FLOAT: a promise that nothing waits for.
    Float,
    /// K-SDKCALL: an argument the SDK cannot take.
    SdkArg,
    /// K-NOSPREAD: spreading an SDK object.
    Spread,
    /// G8: `new` with anything but `Date`, `Map`, `Set`, `Error`.
    New,
    /// A class declaration or expression, or `super`.
    Class,
    /// `this`.
    This,
    /// An optional call `?.()`.
    OptCall,
    /// K-DATACALL: not a method of plain data.
    NoDataMethod,
    /// Reading a caught value beyond its known fields.
    Unknown,
    /// G7: a banned property name.
    Banned,
    /// G4: an angle-bracket shape TypeScript may read as type arguments.
    Angle,
    /// A `switch` statement.
    Switch,
    /// A callee that is not a name or `.name`.
    Callee,
    /// K-FN-FWD: a forward or recursive call that needs a result type.
    ReturnType,
    /// 2.1: a character outside ASCII, or an invisible one, in code.
    Char,
    /// An invalid regular-expression pattern or flag.
    Regex,
    /// A `var` declaration.
    Var,
    /// A `function` expression.
    FuncExpr,
    /// The `delete` operator.
    Delete,
    /// A bitwise operator.
    Bitwise,
    /// The comma operator.
    Comma,
    /// A label, or `break label;`.
    Label,
    /// A `do`-`while` loop.
    Do,
    /// A generator function or `yield`.
    Generator,
    /// A tagged template.
    Tagged,
    /// A `type`, `interface`, `enum`, `namespace` or `declare` declaration.
    TypeDecl,
    /// A result type on an arrow function.
    ArrowType,
    /// Type arguments on a call, type parameters, or `<T>expr`.
    TypeArgs,
    /// A function, module or built-in name used outside its forms.
    NotValue,
    /// K-SDKCALL: a property called as a method.
    NotCallable,
    /// K-FOR: a promise used as a test.
    AwaitTest,
    /// S3 / G6: a name declared twice in one scope, or a duplicate parameter.
    Redeclare,
    /// S3: a declaration binding a built-in name or `main`.
    Rebind,
    /// G6: a binding named by a reserved word, `arguments` or `eval`.
    Reserved,
    /// S4 / G3 / G6: a write to anything but a `let`, an invalid target, or an
    /// assignment used as a sub-expression.
    Assign,
    /// G6: `const` without an initializer.
    Init,
    /// G6: `break` or `continue` outside a loop.
    Break,
    /// S5: `await` outside an `async` function.
    Await,
    /// G6: `**` after a unary operator, or `??` mixed with `||` / `&&`.
    Paren,
    /// G6: an invalid escape in a string or template.
    Escape,
    /// Nesting deeper than the parser's limit.
    Depth,
    /// Malformed text no more specific code describes.
    Syntax,
    /// A non-data value where only data may go.
    NotData,
    /// `for…of` over something that is not iterable.
    Iterate,
    /// The `void` operator.
    Void,
    /// The `in` operator.
    In,
    /// TypeScript's `satisfies`.
    Satisfies,
    /// A decorator `@`.
    Decorator,
    /// A rest parameter `...args`.
    Rest,
    /// A `for`-`in` loop.
    ForIn,
    /// A method, getter or setter in an object literal.
    Method,
    /// G2: a line break where it is not allowed and no `;` is implied.
    LineBreak,
    /// An `export` other than `export async function main`.
    Export,
    /// A statement outside any function.
    TopLevel,
    /// A hashbang or an HTML-like comment (`<!--`, `-->`).
    Comment,
    /// `instanceof` with a right side other than `Error`.
    InstanceOf,
}

impl ErrorCode {
    /// Every code, in declaration order.
    pub const ALL: &'static [ErrorCode] = &[
        Self::Semi,
        Self::Import,
        Self::Name,
        Self::Context,
        Self::Uncalled,
        Self::Index,
        Self::Hidden,
        Self::NoMember,
        Self::Kind,
        Self::Arg,
        Self::Mixed,
        Self::Key,
        Self::Raw,
        Self::Result,
        Self::ModuleArg,
        Self::Fn,
        Self::Float,
        Self::SdkArg,
        Self::Spread,
        Self::New,
        Self::Class,
        Self::This,
        Self::OptCall,
        Self::NoDataMethod,
        Self::Unknown,
        Self::Banned,
        Self::Angle,
        Self::Switch,
        Self::Callee,
        Self::ReturnType,
        Self::Char,
        Self::Regex,
        Self::Var,
        Self::FuncExpr,
        Self::Delete,
        Self::Bitwise,
        Self::Comma,
        Self::Label,
        Self::Do,
        Self::Generator,
        Self::Tagged,
        Self::TypeDecl,
        Self::ArrowType,
        Self::TypeArgs,
        Self::NotValue,
        Self::NotCallable,
        Self::AwaitTest,
        Self::Redeclare,
        Self::Rebind,
        Self::Reserved,
        Self::Assign,
        Self::Init,
        Self::Break,
        Self::Await,
        Self::Paren,
        Self::Escape,
        Self::Depth,
        Self::Syntax,
        Self::NotData,
        Self::Iterate,
        Self::Void,
        Self::In,
        Self::Satisfies,
        Self::Decorator,
        Self::Rest,
        Self::ForIn,
        Self::Method,
        Self::LineBreak,
        Self::Export,
        Self::TopLevel,
        Self::Comment,
        Self::InstanceOf,
    ];

    /// The codes `parse` reports: the grammar and the static rules (G1-G8,
    /// S1-S5). Every one of them has a test snapshot.
    pub const PARSER: &'static [ErrorCode] = &[
        Self::Semi,
        Self::Import,
        Self::Name,
        Self::Context,
        Self::New,
        Self::Class,
        Self::This,
        Self::OptCall,
        Self::Banned,
        Self::Angle,
        Self::Switch,
        Self::Char,
        Self::Regex,
        Self::Var,
        Self::FuncExpr,
        Self::Delete,
        Self::Bitwise,
        Self::Comma,
        Self::Label,
        Self::Do,
        Self::Generator,
        Self::Tagged,
        Self::TypeDecl,
        Self::ArrowType,
        Self::TypeArgs,
        Self::NotValue,
        Self::Redeclare,
        Self::Rebind,
        Self::Reserved,
        Self::Assign,
        Self::Init,
        Self::Break,
        Self::Await,
        Self::Paren,
        Self::Escape,
        Self::Depth,
        Self::Syntax,
        Self::Void,
        Self::In,
        Self::Satisfies,
        Self::Decorator,
        Self::Rest,
        Self::ForIn,
        Self::Method,
        Self::LineBreak,
        Self::Export,
        Self::TopLevel,
        Self::Comment,
        Self::InstanceOf,
    ];

    /// The code as written in diagnostics, e.g. `E-SEMI`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Semi => "E-SEMI",
            Self::Import => "E-IMPORT",
            Self::Name => "E-NAME",
            Self::Context => "E-CONTEXT",
            Self::Uncalled => "E-UNCALLED",
            Self::Index => "E-INDEX",
            Self::Hidden => "E-HIDDEN",
            Self::NoMember => "E-NOMEMBER",
            Self::Kind => "E-KIND",
            Self::Arg => "E-ARG",
            Self::Mixed => "E-MIXED",
            Self::Key => "E-KEY",
            Self::Raw => "E-RAW",
            Self::Result => "E-RESULT",
            Self::ModuleArg => "E-MODULEARG",
            Self::Fn => "E-FN",
            Self::Float => "E-FLOAT",
            Self::SdkArg => "E-SDKARG",
            Self::Spread => "E-SPREAD",
            Self::New => "E-NEW",
            Self::Class => "E-CLASS",
            Self::This => "E-THIS",
            Self::OptCall => "E-OPTCALL",
            Self::NoDataMethod => "E-NODATAMETHOD",
            Self::Unknown => "E-UNKNOWN",
            Self::Banned => "E-BANNED",
            Self::Angle => "E-ANGLE",
            Self::Switch => "E-SWITCH",
            Self::Callee => "E-CALLEE",
            Self::ReturnType => "E-RETURNTYPE",
            Self::Char => "E-CHAR",
            Self::Regex => "E-REGEX",
            Self::Var => "E-VAR",
            Self::FuncExpr => "E-FUNCEXPR",
            Self::Delete => "E-DELETE",
            Self::Bitwise => "E-BITWISE",
            Self::Comma => "E-COMMA",
            Self::Label => "E-LABEL",
            Self::Do => "E-DO",
            Self::Generator => "E-GENERATOR",
            Self::Tagged => "E-TAGGED",
            Self::TypeDecl => "E-TYPEDECL",
            Self::ArrowType => "E-ARROWTYPE",
            Self::TypeArgs => "E-TYPEARGS",
            Self::NotValue => "E-NOTVALUE",
            Self::NotCallable => "E-NOTCALLABLE",
            Self::AwaitTest => "E-AWAITTEST",
            Self::Redeclare => "E-REDECLARE",
            Self::Rebind => "E-REBIND",
            Self::Reserved => "E-RESERVED",
            Self::Assign => "E-ASSIGN",
            Self::Init => "E-INIT",
            Self::Break => "E-BREAK",
            Self::Await => "E-AWAIT",
            Self::Paren => "E-PAREN",
            Self::Escape => "E-ESCAPE",
            Self::Depth => "E-DEPTH",
            Self::Syntax => "E-SYNTAX",
            Self::NotData => "E-NOTDATA",
            Self::Iterate => "E-ITERATE",
            Self::Void => "E-VOID",
            Self::In => "E-IN",
            Self::Satisfies => "E-SATISFIES",
            Self::Decorator => "E-DECORATOR",
            Self::Rest => "E-REST",
            Self::ForIn => "E-FORIN",
            Self::Method => "E-METHOD",
            Self::LineBreak => "E-LINEBREAK",
            Self::Export => "E-EXPORT",
            Self::TopLevel => "E-TOPLEVEL",
            Self::Comment => "E-COMMENT",
            Self::InstanceOf => "E-INSTANCEOF",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for ErrorCode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// A range of the source: byte offsets, plus the line and character column of
/// its start (both from 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    /// Byte offset of the first character.
    pub start: usize,
    /// Byte offset just past the last character.
    pub end: usize,
    /// Line of `start`, from 1. Lines end at LF, CR, CRLF, U+2028 or U+2029.
    pub line: u32,
    /// Column of `start` in characters (Unicode scalar values), from 1.
    pub col: u32,
}

/// Maps byte offsets of one source text to lines and character columns.
#[derive(Debug, Clone)]
pub struct LineIndex {
    /// Byte offset where each line starts.
    line_starts: Vec<usize>,
    /// Byte offset of every character wider than one byte, with the number of
    /// extra bytes before and including it, in text order.
    wide_chars: Vec<(usize, usize)>,
}

impl LineIndex {
    /// Indexes `src`.
    pub fn new(src: &str) -> Self {
        let mut line_starts = vec![0];
        let mut wide_chars = Vec::new();
        let mut extra = 0;
        let mut chars = src.char_indices().peekable();

        while let Some((offset, ch)) = chars.next() {
            let width = ch.len_utf8();
            if width > 1 {
                extra += width - 1;
                wide_chars.push((offset, extra));
            }

            let ends_line = match ch {
                '\n' | '\u{2028}' | '\u{2029}' => true,
                // CRLF is one line terminator: the line ends at the LF.
                '\r' => !matches!(chars.peek(), Some((_, '\n'))),
                _ => false,
            };
            if ends_line {
                line_starts.push(offset + width);
            }
        }

        Self {
            line_starts,
            wide_chars,
        }
    }

    /// The line (from 1) and character column (from 1) of byte `offset`.
    pub fn position(&self, offset: usize) -> (u32, u32) {
        let line = self.line_starts.partition_point(|start| *start <= offset);
        let line_start = line
            .checked_sub(1)
            .and_then(|index| self.line_starts.get(index))
            .copied()
            .unwrap_or(0);

        let extra_before = |at: usize| {
            let count = self.wide_chars.partition_point(|(wide, _)| *wide < at);
            count
                .checked_sub(1)
                .and_then(|index| self.wide_chars.get(index))
                .map_or(0, |(_, extra)| *extra)
        };
        let bytes = offset.saturating_sub(line_start);
        let wide = extra_before(offset).saturating_sub(extra_before(line_start));
        let col = bytes.saturating_sub(wide) + 1;

        (to_u32(line), to_u32(col))
    }

    /// A span from byte `start` to byte `end`.
    pub fn span(&self, start: usize, end: usize) -> Span {
        let (line, col) = self.position(start);
        Span {
            start,
            end: end.max(start),
            line,
            col,
        }
    }
}

/// Saturating conversion for line and column numbers.
fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// One reason a program is refused, written for the agent that has to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Which rule refused it.
    pub code: ErrorCode,
    /// Where.
    pub span: Span,
    /// What is there, in the program's own words.
    pub found: String,
    /// Why it is not allowed.
    pub why: String,
    /// The allowed form, using the program's names, when there is one.
    pub write: Option<String>,
}

impl Diagnostic {
    /// A diagnostic with every part given. Line breaks inside a part (from
    /// quoted source) become single spaces, so each part stays on its line.
    pub fn new(
        code: ErrorCode,
        span: Span,
        found: impl Into<String>,
        why: impl Into<String>,
        write: Option<String>,
    ) -> Self {
        Self {
            code,
            span,
            found: one_line(&found.into()),
            why: one_line(&why.into()),
            write: write.map(|write| one_line(&write)),
        }
    }

    /// Renders the five-part form of section 7: the header, the source line
    /// indented four spaces, carets under the span, then `found`, `why` and
    /// `write`.
    pub fn render(&self, src: &str) -> String {
        let line_text = line_at(src, self.span.start);
        let line_start = line_text.start;
        let before = src.get(line_start..self.span.start).unwrap_or("");
        let span_end = self.span.end.min(line_start + line_text.text.len());
        let inside = src.get(self.span.start..span_end).unwrap_or("");

        // Keep tabs in the caret line so the carets stay under the span.
        let pad: String = before
            .chars()
            .map(|ch| if ch == '\t' { '\t' } else { ' ' })
            .collect();
        let carets = "^".repeat(inside.chars().count().max(1));

        let mut out = format!(
            "error[{}] {}:{}\n    {}\n    {}{}\nfound: {}\nwhy:   {}\n",
            self.code,
            self.span.line,
            self.span.col,
            line_text.text,
            pad,
            carets,
            self.found,
            self.why
        );
        if let Some(write) = &self.write {
            out.push_str("write: ");
            out.push_str(write);
            out.push('\n');
        }
        out
    }
}

/// `text` with each line break and the white space around it replaced by
/// one space.
fn one_line(text: &str) -> String {
    let is_break = |ch: char| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    if !text.contains(is_break) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for (index, line) in text.split(is_break).enumerate() {
        let line = if index == 0 {
            line.trim_end()
        } else {
            line.trim()
        };
        if index > 0 && !line.is_empty() && !out.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}

/// The text of one source line, without its terminator.
struct LineText<'a> {
    /// The line.
    text: &'a str,
    /// Byte offset of the line's start.
    start: usize,
}

/// The line holding byte `offset`.
fn line_at(src: &str, offset: usize) -> LineText<'_> {
    let offset = offset.min(src.len());
    let is_terminator = |ch: char| matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}');

    let start = src
        .get(..offset)
        .and_then(|head| head.char_indices().rev().find(|(_, ch)| is_terminator(*ch)))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let end = src
        .get(offset..)
        .and_then(|tail| tail.char_indices().find(|(_, ch)| is_terminator(*ch)))
        .map_or(src.len(), |(index, _)| offset + index);

    LineText {
        text: src.get(start..end).unwrap_or(""),
        start,
    }
}

#[cfg(test)]
mod test;
