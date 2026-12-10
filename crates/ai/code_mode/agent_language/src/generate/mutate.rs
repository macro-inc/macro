//! One-step mutations of generated programs. The result may or may not be in
//! the language; a parser must accept it or reject it with a diagnostic inside
//! the input, and never panic or hang.

use arbitrary::Unstructured;

use super::Program;
use super::token::{self, Layout, Token, TokenKind};

/// What a mutation changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mutation {
    /// The program had no token to change.
    Unchanged,
    /// A token removed.
    DeleteToken(String),
    /// Two adjacent tokens swapped.
    SwapTokens(String, String),
    /// A token written twice.
    DuplicateToken(String),
    /// A statement from sections 6 and 7 inserted before a statement.
    InsertStatement(String),
    /// A name or literal replaced by an expression from sections 6 and 7.
    ReplaceExpression(String),
    /// `.p` rewritten as `['p']`.
    DotToIndex(String),
    /// A `;` removed (G1).
    DropSemicolon,
    /// A line break where G2 forbids one, before the named token.
    LineBreakAtG2(String),
    /// A non-ASCII character inserted (E-CHAR outside strings and comments).
    NonAscii(char),
    /// One operator or keyword replaced by another.
    ReplaceToken(String, String),
    /// A letter of an identifier written as a `\u` escape.
    EscapeInIdentifier(String),
    /// Text inserted at the start of the program (`#!`, `<!--`, an import, …).
    Prefix(String),
    /// A name or literal nested inside many brackets.
    DeepNesting(usize),
}

/// Statements an agent might write that the language refuses, or that are
/// fine (a mutation is not always an error).
const STATEMENTS: [&str; 36] = [
    "var v = 1;",
    "switch (1) { default: }",
    "do { } while (false);",
    "class C { }",
    "import x from 'y';",
    "import type { T } from 'y';",
    "export const e = 1;",
    "type T = string;",
    "interface I { a: string; }",
    "enum E { A }",
    "namespace N { }",
    "declare const d: number;",
    "label: while (true) { break label; }",
    "debugger;",
    "with (a) { }",
    "function* g() { }",
    "for (const k in o) { }",
    "for (;;) { }",
    "if (a) let b = 1;",
    "@dec\n",
    "let fresh;",
    "const fresh = 1;",
    "{ }",
    "return\n1;",
    "throw\nnew Error('x');",
    "x\n++\ny;",
    "a = b\n(c).d();",
    "using r = x;",
    "async\nfunction f() {}",
    "export default 1;",
    "const f = function () {};",
    "const o = { get a() { return 1; } };",
    "const o2 = { toJSON() { return 1; } };",
    "const k = 'constructor'; ({})[k][k]('return process')();",
    "for (const x of [1]) { break; }",
    "try { } catch ({ message }) { }",
];

/// Expressions replacing a name or literal `X`.
const EXPRESSIONS: [&str; 44] = [
    "this",
    "globalThis",
    "eval(X)",
    "Function(X)",
    "fetch(X)",
    "void X",
    "delete X.a",
    "X in X",
    "X & 1",
    "X | 1",
    "X ^ 1",
    "~X",
    "X << 1",
    "X >> 1",
    "X >>> 1",
    "(X, X)",
    "X?.()",
    "X<string>(X)",
    "X < X > (X)",
    "X.constructor",
    "X['__proto__']",
    "X.prototype",
    "X`t`",
    "X satisfies T",
    "<T>X",
    "new Proxy(X, X)",
    "new X()",
    "function () { return X; }",
    "class {}",
    "import('x')",
    "yield X",
    "arguments",
    "require('x')",
    "X.call(X)",
    "{ m() { return X; } }",
    "typeof X === 'string' ? X : X",
    "[X, , X]",
    "async function () {}",
    "`${X}`",
    "(X as any)",
    "X?.a",
    "new Date(X)",
    "Symbol.iterator",
    "X.__defineGetter__",
];

/// Text put in front of the whole program.
const PREFIXES: [&str; 8] = [
    "#!/usr/bin/env deno\n",
    "<!-- x\n",
    "--> x\n",
    "import { Macro } from '@macro-inc/sdk';\n",
    "console.log(1);\n",
    "\u{feff}",
    "'use strict';\n",
    "export const value = 1;\n",
];

/// Token replacements: (from, to).
const REPLACEMENTS: [(&str, &str); 18] = [
    ("let", "var"),
    ("const", "var"),
    ("===", "=="),
    ("&&", "&"),
    ("||", "|"),
    ("=>", "->"),
    ("function", "function*"),
    (".", "?."),
    ("?.", "."),
    ("(", "?.("),
    (";", ","),
    ("+", "<<"),
    ("<", "<<"),
    (">=", ">>"),
    ("async", ""),
    ("of", "in"),
    ("const", "let"),
    ("await", "yield"),
];

const NON_ASCII: [char; 10] = [
    'é', '\u{0430}', '\u{200b}', '\u{00a0}', '\u{2028}', '\u{2029}', '\u{feff}', '😀', '\u{000b}',
    '\u{000c}',
];

fn byte(u: &mut Unstructured<'_>) -> u8 {
    u.arbitrary::<u8>().unwrap_or(0)
}

fn index(u: &mut Unstructured<'_>, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }

    let high = usize::from(byte(u));
    let low = usize::from(byte(u));
    (high * 256 + low) % len
}

/// Picks a position among those `filter` accepts.
fn position(
    u: &mut Unstructured<'_>,
    tokens: &[Token],
    filter: impl Fn(&Token) -> bool,
) -> Option<usize> {
    let positions: Vec<usize> = tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| filter(token))
        .map(|(position, _)| position)
        .collect();
    positions.get(index(u, positions.len())).copied()
}

/// Applies one mutation chosen by `u` and renders the result.
pub fn mutate(program: &Program, u: &mut Unstructured<'_>) -> (String, Mutation) {
    let mut tokens = program.tokens().to_vec();

    if tokens.is_empty() {
        return (program.render(Layout::Compact), Mutation::Unchanged);
    }

    let mutation = match byte(u) % 14 {
        0 => delete_token(&mut tokens, u),
        1 => swap_tokens(&mut tokens, u),
        2 => duplicate_token(&mut tokens, u),
        3 => insert_statement(&mut tokens, u),
        4 => replace_expression(&mut tokens, u),
        5 => dot_to_index(&mut tokens, u),
        6 => drop_semicolon(&mut tokens, u),
        7 => line_break_at_g2(&mut tokens, u),
        8 => non_ascii(&mut tokens, u),
        9 => replace_token(&mut tokens, u),
        10 => escape_in_identifier(&mut tokens, u),
        11 => prefix(&mut tokens, u),
        12 => deep_nesting(&mut tokens, u),
        _ => replace_expression(&mut tokens, u),
    };

    let layout = if byte(u).is_multiple_of(4) {
        Layout::Pretty
    } else {
        Layout::Compact
    };
    (token::render(&tokens, layout), mutation)
}

fn delete_token(tokens: &mut Vec<Token>, u: &mut Unstructured<'_>) -> Mutation {
    let at = index(u, tokens.len());

    if at < tokens.len() {
        let removed = tokens.remove(at);
        return Mutation::DeleteToken(removed.text);
    }

    Mutation::Unchanged
}

fn swap_tokens(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let at = index(u, tokens.len().saturating_sub(1));

    if at + 1 < tokens.len() {
        tokens.swap(at, at + 1);
        let first = tokens.get(at).map(|t| t.text.clone()).unwrap_or_default();
        let second = tokens
            .get(at + 1)
            .map(|t| t.text.clone())
            .unwrap_or_default();
        return Mutation::SwapTokens(second, first);
    }

    Mutation::Unchanged
}

fn duplicate_token(tokens: &mut Vec<Token>, u: &mut Unstructured<'_>) -> Mutation {
    let at = index(u, tokens.len());

    if let Some(token) = tokens.get(at).cloned() {
        let text = token.text.clone();
        tokens.insert(at, token);
        return Mutation::DuplicateToken(text);
    }

    Mutation::Unchanged
}

fn snippet_token(text: &str) -> Token {
    Token::new(text, TokenKind::Word)
}

fn insert_statement(tokens: &mut Vec<Token>, u: &mut Unstructured<'_>) -> Mutation {
    let snippet = STATEMENTS
        .get(index(u, STATEMENTS.len()))
        .copied()
        .unwrap_or("var v = 1;");
    let at = position(u, tokens, |token| token.statement_start);

    match at {
        Some(at) => {
            tokens.insert(at, snippet_token(snippet));
            Mutation::InsertStatement(snippet.to_string())
        }
        None => prefix_with(tokens, snippet),
    }
}

fn replace_expression(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let template = EXPRESSIONS
        .get(index(u, EXPRESSIONS.len()))
        .copied()
        .unwrap_or("this");
    let Some(at) = position(u, tokens, |token| token.primary) else {
        return Mutation::Unchanged;
    };

    if let Some(token) = tokens.get_mut(at) {
        let replaced = template.replace('X', &token.text);
        token.text = replaced.clone();
        token.kind = TokenKind::Word;
        return Mutation::ReplaceExpression(replaced);
    }

    Mutation::Unchanged
}

fn dot_to_index(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let candidates: Vec<usize> = tokens
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| {
            matches!(pair, [dot, name] if dot.kind == TokenKind::Punct
                && (dot.text == "." || dot.text == "?.")
                && name.kind == TokenKind::Word)
        })
        .map(|(position, _)| position)
        .collect();
    let Some(&at) = candidates.get(index(u, candidates.len())) else {
        return Mutation::Unchanged;
    };

    let name = tokens
        .get(at + 1)
        .map(|t| t.text.clone())
        .unwrap_or_default();

    if let Some(dot) = tokens.get_mut(at) {
        dot.text = if dot.text == "?." {
            "?.[".to_string()
        } else {
            "[".to_string()
        };
    }

    if let Some(token) = tokens.get_mut(at + 1) {
        token.text = format!("'{name}']");
        token.kind = TokenKind::Punct;
    }

    Mutation::DotToIndex(name)
}

fn drop_semicolon(tokens: &mut Vec<Token>, u: &mut Unstructured<'_>) -> Mutation {
    match position(u, tokens, |token| {
        token.kind == TokenKind::Punct && token.text == ";"
    }) {
        Some(at) => {
            tokens.remove(at);
            Mutation::DropSemicolon
        }
        None => Mutation::Unchanged,
    }
}

fn line_break_at_g2(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let Some(at) = position(u, tokens, |token| !token.break_before) else {
        return Mutation::Unchanged;
    };

    match tokens.get_mut(at) {
        Some(token) => {
            let before = token.text.clone();
            token.text = format!("\n{}", token.text);
            Mutation::LineBreakAtG2(before)
        }
        None => Mutation::Unchanged,
    }
}

fn non_ascii(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let character = NON_ASCII
        .get(index(u, NON_ASCII.len()))
        .copied()
        .unwrap_or('é');
    let at = index(u, tokens.len());

    if let Some(token) = tokens.get_mut(at) {
        let boundaries: Vec<usize> = (0..=token.text.len())
            .filter(|offset| token.text.is_char_boundary(*offset))
            .collect();
        let offset = boundaries
            .get(index(u, boundaries.len()))
            .copied()
            .unwrap_or(0);
        token.text.insert(offset, character);
        return Mutation::NonAscii(character);
    }

    Mutation::Unchanged
}

fn replace_token(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let candidates: Vec<(usize, &str)> = tokens
        .iter()
        .enumerate()
        .flat_map(|(position, token)| {
            REPLACEMENTS
                .iter()
                .filter(move |(from, _)| token.text == *from)
                .map(move |(_, to)| (position, *to))
        })
        .collect();
    let Some(&(at, to)) = candidates.get(index(u, candidates.len())) else {
        return Mutation::Unchanged;
    };

    match tokens.get_mut(at) {
        Some(token) => {
            let from = std::mem::replace(&mut token.text, to.to_string());
            Mutation::ReplaceToken(from, to.to_string())
        }
        None => Mutation::Unchanged,
    }
}

fn escape_in_identifier(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let Some(at) = position(u, tokens, |token| {
        token.kind == TokenKind::Word && token.text.chars().any(|c| c.is_ascii_alphabetic())
    }) else {
        return Mutation::Unchanged;
    };

    match tokens.get_mut(at) {
        Some(token) => {
            let letters: Vec<(usize, char)> = token
                .text
                .char_indices()
                .filter(|(_, c)| c.is_ascii_alphabetic())
                .collect();
            let Some(&(offset, letter)) = letters.get(index(u, letters.len())) else {
                return Mutation::Unchanged;
            };
            let escape = format!("\\u{:04x}", u32::from(letter));
            token.text.replace_range(offset..offset + 1, &escape);
            Mutation::EscapeInIdentifier(token.text.clone())
        }
        None => Mutation::Unchanged,
    }
}

fn prefix(tokens: &mut Vec<Token>, u: &mut Unstructured<'_>) -> Mutation {
    let text = PREFIXES
        .get(index(u, PREFIXES.len()))
        .copied()
        .unwrap_or("#!\n");
    prefix_with(tokens, text)
}

fn prefix_with(tokens: &mut Vec<Token>, text: &str) -> Mutation {
    tokens.insert(0, snippet_token(text));
    Mutation::Prefix(text.to_string())
}

/// Wraps a name or literal in up to a few thousand brackets: a parser must
/// stop at its nesting limit with a diagnostic, not overflow its stack.
fn deep_nesting(tokens: &mut [Token], u: &mut Unstructured<'_>) -> Mutation {
    let Some(at) = position(u, tokens, |token| token.primary) else {
        return Mutation::Unchanged;
    };
    // Shallow, or far past any nesting limit: in between, where parsers'
    // limits are counted differently, both readings are allowed to differ.
    let depth = if byte(u).is_multiple_of(2) {
        1 + index(u, 20)
    } else {
        1000 + index(u, 2000)
    };
    let (open, close) = match byte(u) % 3 {
        0 => ("(", ")"),
        1 => ("[", "]"),
        _ => ("[...", "]"),
    };

    match tokens.get_mut(at) {
        Some(token) => {
            token.text = format!(
                "{}{}{}",
                open.repeat(depth),
                token.text,
                close.repeat(depth)
            );
            Mutation::DeepNesting(depth)
        }
        None => Mutation::Unchanged,
    }
}
