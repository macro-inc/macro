//! 2.4 Expressions, and the arrow functions of 2.3.

use super::brackets::AfterParen;
use super::lexical::is_reserved;
use super::{PError, PResult, Parser, cut};
use crate::ast::{
    Argument, ArrayElement, ArrowBody, ArrowFunction, AsTarget, AssignOperator, BinaryOperator,
    Expression, ExpressionKind, Ident, LiteralPropertyName, PropertyDefinition, PropertyName,
    UnaryOperator, UpdateOperator,
};
use crate::diagnostic::ErrorCode;

/// The binary operator levels of 2.4, loosest first: the production, its
/// precedence and its operators. `binary_expression` climbs this table.
/// `as` is TypeScript's `AsExpression` at the relational level.
pub const BINARY_LEVELS: &[(&str, u8, &[&str])] = &[
    ("LogicalORExpression", 1, &["||"]),
    ("CoalesceExpression", 1, &["??"]),
    ("LogicalANDExpression", 2, &["&&"]),
    ("EqualityExpression", 3, &["==", "!=", "===", "!=="]),
    (
        "RelationalExpression",
        4,
        &["<", ">", "<=", ">=", "instanceof", "as"],
    ),
    ("AdditiveExpression", 5, &["+", "-"]),
    ("MultiplicativeExpression", 6, &["*", "/", "%"]),
    ("ExponentiationExpression", 7, &["**"]),
];

/// G7: property names that lead to the `Function` constructor, a prototype
/// object or an accessor.
pub(crate) const BANNED_NAMES: &[&str] = &[
    "constructor",
    "prototype",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// The names `new` may take (G8).
const NEW_NAMES: &[&str] = &["Date", "Map", "Set", "Error"];

/// The binary operator for an operator's text.
fn binary_operator(op: &str) -> Option<BinaryOperator> {
    Some(match op {
        "||" => BinaryOperator::Or,
        "&&" => BinaryOperator::And,
        "??" => BinaryOperator::Coalesce,
        "==" => BinaryOperator::LooseEqual,
        "!=" => BinaryOperator::LooseNotEqual,
        "===" => BinaryOperator::StrictEqual,
        "!==" => BinaryOperator::StrictNotEqual,
        "<" => BinaryOperator::Less,
        ">" => BinaryOperator::Greater,
        "<=" => BinaryOperator::LessEqual,
        ">=" => BinaryOperator::GreaterEqual,
        "+" => BinaryOperator::Add,
        "-" => BinaryOperator::Subtract,
        "*" => BinaryOperator::Multiply,
        "/" => BinaryOperator::Divide,
        "%" => BinaryOperator::Remainder,
        "**" => BinaryOperator::Exponent,
        _ => return None,
    })
}

/// The assignment operator for a punctuator.
fn assign_operator(op: &str) -> Option<AssignOperator> {
    Some(match op {
        "=" => AssignOperator::Assign,
        "+=" => AssignOperator::Add,
        "-=" => AssignOperator::Subtract,
        "*=" => AssignOperator::Multiply,
        "/=" => AssignOperator::Divide,
        "%=" => AssignOperator::Remainder,
        "**=" => AssignOperator::Exponent,
        "&&=" => AssignOperator::And,
        "||=" => AssignOperator::Or,
        "??=" => AssignOperator::Coalesce,
        _ => return None,
    })
}

/// Whether `name` is a G7 banned property name.
pub(crate) fn is_banned(name: &str) -> bool {
    BANNED_NAMES.contains(&name)
}

/// A unary expression written without parentheses (`-a`, `await a`), which
/// may not be the left operand of `**`.
fn is_unary(expression: &Expression) -> bool {
    matches!(
        expression.kind,
        ExpressionKind::Unary { .. } | ExpressionKind::Await(_)
    )
}

/// Whether an expression is an `await` wrapped in parentheses, `as` or `!`.
/// Deno's type stripper drops those parentheses before `**`, which V8 then
/// refuses (`(await e) ** n` becomes `await e ** n`).
fn is_wrapped_await(expression: &Expression) -> bool {
    let mut current = expression;
    let mut wrapped = false;
    loop {
        match &current.kind {
            ExpressionKind::Paren(inner)
            | ExpressionKind::NonNull(inner)
            | ExpressionKind::As {
                expression: inner, ..
            } => {
                wrapped = true;
                current = inner;
            }
            ExpressionKind::Await(_) => return wrapped,
            _ => return false,
        }
    }
}

/// Whether an expression is `||` / `&&` (`want_logical`) or `??` (otherwise),
/// unparenthesized.
fn is_logical(expression: &Expression, want_logical: bool) -> bool {
    match &expression.kind {
        ExpressionKind::Binary { operator, .. } => {
            let logical = matches!(operator, BinaryOperator::Or | BinaryOperator::And);
            let coalesce = *operator == BinaryOperator::Coalesce;
            if want_logical { logical } else { coalesce }
        }
        _ => false,
    }
}

/// Whether the expression's last token is a name, `)` or `]`: where a
/// directly following `<` would be read by TypeScript as type arguments.
fn ends_with_name_or_bracket(expression: &Expression) -> bool {
    matches!(
        expression.kind,
        ExpressionKind::Identifier(_)
            | ExpressionKind::Member { .. }
            | ExpressionKind::Index { .. }
            | ExpressionKind::Call { .. }
            | ExpressionKind::Paren(_)
            | ExpressionKind::Array(_)
            | ExpressionKind::New { .. }
    )
}

/// A valid assignment target (G6): a name, or a member expression with no
/// optional link anywhere in its chain.
fn is_assignment_target(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Identifier(_) => true,
        ExpressionKind::Member {
            optional, object, ..
        }
        | ExpressionKind::Index {
            optional, object, ..
        } => !*optional && !has_optional_link(object),
        _ => false,
    }
}

/// Whether a member/call chain contains `?.`.
fn has_optional_link(expression: &Expression) -> bool {
    let mut current = expression;
    loop {
        match &current.kind {
            ExpressionKind::Member {
                optional, object, ..
            }
            | ExpressionKind::Index {
                optional, object, ..
            } => {
                if *optional {
                    return true;
                }
                current = object;
            }
            ExpressionKind::Call { callee, .. } => current = callee,
            ExpressionKind::NonNull(inner) => current = inner,
            _ => return false,
        }
    }
}

impl<'a> Parser<'a> {
    /// The end of the last token before the rest `i`.
    pub(crate) fn end_of(&self, i: &'a str) -> usize {
        self.previous_end(self.offset(i))
    }

    /// An expression node from `start` to the end of the last token before `i`.
    pub(crate) fn node(&self, kind: ExpressionKind, start: usize, i: &'a str) -> Expression {
        Expression {
            kind,
            span: self.span(start, self.end_of(i)),
        }
    }

    /// G7: refuses a banned property name.
    pub(crate) fn check_property_name(
        &self,
        name: &str,
        start: usize,
        end: usize,
        written: &str,
    ) -> Result<(), nom::Err<PError>> {
        if is_banned(name) {
            return Err(self.fatal(
                ErrorCode::Banned,
                start,
                end,
                format!("{written}, a property name that cannot be used"),
                "`constructor`, `prototype`, `__proto__` and the accessor helpers lead from a value to the Function constructor, a prototype object or an accessor",
                Some("this name cannot be used".to_string()),
            ));
        }
        Ok(())
    }

    /// `Expression : AssignmentExpression` (no comma operator: E-COMMA).
    pub(crate) fn expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let (rest, expression) = self.assignment_expression(i)?;
        if self.at_punct(rest, ",") {
            let at = self.offset(rest);
            return self.removed(
                ErrorCode::Comma,
                at,
                at + 1,
                "the comma operator `,`",
                "separate statements",
            );
        }
        Ok((rest, expression))
    }

    /// `AssignmentExpression`: arrow functions, assignments, or a
    /// `ConditionalExpression`.
    pub(crate) fn assignment_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let _guard = self.enter(i)?;
        let start = self.offset(i);
        let (rest, arrow) = self.arrow_function(i)?;
        if let Some(arrow) = arrow {
            return Ok((rest, arrow));
        }

        let (rest, left) = self.conditional_expression(i)?;
        let Some(op) = self.peek_punct(rest) else {
            return Ok((rest, left));
        };
        let at = self.offset(rest);
        if matches!(op, "&=" | "|=" | "^=" | "<<=" | ">>=" | ">>>=") {
            return self.removed(
                ErrorCode::Bitwise,
                at,
                at + op.len(),
                format!("the bitwise assignment `{op}`"),
                "`Math` functions",
            );
        }
        let Some(operator) = assign_operator(op) else {
            return Ok((rest, left));
        };
        if !is_assignment_target(&left) {
            return self.refuse(
                ErrorCode::Assign,
                left.span.start,
                left.span.end,
                format!("`{}` as the target of `{op}`", self.text(left.span.start, left.span.end)),
                "only a name or a member such as `obj.field` or `list[i]` (without `?.`) can be assigned",
                Some("assign to a `let` name or to a member of plain data".to_string()),
            );
        }
        let (rest, _) = self.punctuator(rest, op)?;
        let (rest, value) = cut(self.assignment_expression(rest))?;
        let kind = ExpressionKind::Assign {
            operator,
            target: Box::new(left),
            value: Box::new(value),
        };
        Ok((rest, self.node(kind, start, rest)))
    }

    /// `ArrowFunction` and `AsyncArrowFunction`. Returns `None`, consuming
    /// nothing, when the text is not an arrow function.
    pub(crate) fn arrow_function(&self, i: &'a str) -> PResult<'a, Option<Expression>> {
        let start = self.offset(i);

        if self.at_word(i, "async") {
            let (after, _) = self.keyword(i, "async")?;
            if self.at_punct(after, "=>") {
                // `async => …`: a parameter named `async`.
                let (rest, name) = self.identifier_name(i)?;
                return self.finish_single_parameter_arrow(rest, name, false, start);
            }
            if self.newline_before(self.offset(after)) {
                return Ok((i, None));
            }
            if self.at_word(after, "function") {
                return self.function_expression(after, start);
            }
            if let Some(word) = self.peek_word(after).filter(|w| !is_reserved(w)) {
                let (rest, name) = self.identifier_name(after)?;
                if self.at_punct(rest, "=>") {
                    let _ = word;
                    return self.finish_single_parameter_arrow(rest, name, true, start);
                }
                return Ok((i, None));
            }
            if self.at_punct(after, "(") {
                return self.parenthesized_arrow(i, after, true, start);
            }
            if self.at_punct(after, "<") {
                // `async <T>(items: T[]) => …`: without this it reads as
                // `async < T > (…)` and fails at the first `:`.
                let at = self.offset(after);
                return self.removed(
                    ErrorCode::TypeArgs,
                    at,
                    at + 1,
                    "type parameters `<T>` on an arrow function",
                    "drop `<…>` and name the types: `async (items: Task[], n: number) => …`",
                );
            }
            return Ok((i, None));
        }

        if self.peek_word(i).is_some_and(|w| !is_reserved(w)) {
            let (rest, name) = self.identifier_name(i)?;
            if self.at_punct(rest, "=>") {
                return self.finish_single_parameter_arrow(rest, name, false, start);
            }
            return Ok((i, None));
        }

        if self.at_punct(i, "(") {
            return self.parenthesized_arrow(i, i, false, start);
        }
        Ok((i, None))
    }

    /// `async function` or `function` in expression position: E-FUNCEXPR.
    fn function_expression<T>(&self, at_function: &'a str, start: usize) -> PResult<'a, T> {
        let (after, _) = self.keyword(at_function, "function")?;
        if self.at_punct(after, "*") {
            let at = self.offset(after);
            return self.removed(
                ErrorCode::Generator,
                start,
                at + 1,
                "a generator function `function*`",
                "a loop",
            );
        }
        let end = self.end_of(after);
        self.removed(
            ErrorCode::FuncExpr,
            start,
            end,
            "a `function` expression",
            "an arrow function: `(x) => …`, or a `function` declaration statement",
        )
    }

    /// `ArrowParameters : BindingIdentifier` followed by `=>` at `rest`.
    fn finish_single_parameter_arrow(
        &self,
        rest: &'a str,
        name: Ident,
        is_async: bool,
        start: usize,
    ) -> PResult<'a, Option<Expression>> {
        let parameter = crate::ast::FormalParameter {
            span: name.span,
            target: crate::ast::BindingTarget::Identifier(name),
            optional: false,
            type_annotation: None,
            init: None,
        };
        let (rest, arrow) = self.arrow_rest(rest, vec![parameter], is_async, start)?;
        Ok((rest, Some(arrow)))
    }

    /// `( FormalParameters ) =>`: the text is read as parameters only when
    /// `=>` follows its matching `)` (found by a bracket scan, so each `(` is
    /// parsed once); otherwise it is left to `parenthesized_expression`.
    fn parenthesized_arrow(
        &self,
        i: &'a str,
        at_paren: &'a str,
        is_async: bool,
        start: usize,
    ) -> PResult<'a, Option<Expression>> {
        match self.after_matching_paren(self.offset(at_paren)) {
            AfterParen::Other => Ok((i, None)),
            AfterParen::Colon { after_close } => {
                // `(x): T => …` is TypeScript's result type on an arrow;
                // `c ? (x) : y` is a conditional.
                let after = self.src.get(after_close..).unwrap_or("");
                let Ok((after, ())) = self.ws(after) else {
                    return Ok((i, None));
                };
                if let Some(end) = self.type_predicate_end(after) {
                    let colon = self.offset(after);
                    return self.removed(
                        ErrorCode::ArrowType,
                        colon,
                        end,
                        "a type predicate `x is T` as an arrow function's result type",
                        "drop it and keep the test: `.filter((item) => item.type === 'document')`",
                    );
                }
                if let Ok((after_type, _)) = self.type_annotation(after)
                    && self.at_punct(after_type, "=>")
                {
                    let colon = self.offset(after);
                    return self.removed(
                        ErrorCode::ArrowType,
                        colon,
                        self.end_of(after_type),
                        "a result type on an arrow function",
                        "move the result type to a `function` declaration: `async function load(id: string): Promise<Task> { … }`",
                    );
                }
                Ok((i, None))
            }
            AfterParen::Arrow => {
                let (rest, params) = self.arrow_parameters(at_paren)?;
                if !self.at_punct(rest, "=>") {
                    return self.unexpected(rest, "`=>`");
                }
                let (rest, arrow) = self.arrow_rest(rest, params, is_async, start)?;
                Ok((rest, Some(arrow)))
            }
        }
    }

    /// Where `: x is` ends when `at_colon` starts TypeScript's type
    /// predicate (`(item): item is Task => …`), else `None`.
    fn type_predicate_end(&self, at_colon: &'a str) -> Option<usize> {
        let (rest, _) = self.punctuator(at_colon, ":").ok()?;
        let (rest, ()) = self.ws(rest).ok()?;
        let (rest, _) = self.identifier_name(rest).ok()?;
        let (rest, ()) = self.ws(rest).ok()?;
        if !self.at_word(rest, "is") {
            return None;
        }
        Some(self.offset(rest) + "is".len())
    }

    /// `[no LineTerminator here] => ConciseBody`.
    fn arrow_rest(
        &self,
        i: &'a str,
        params: Vec<crate::ast::FormalParameter>,
        is_async: bool,
        start: usize,
    ) -> PResult<'a, Expression> {
        let at = self.offset(i);
        if self.newline_before(at) {
            return self.refuse(
                ErrorCode::LineBreak,
                at,
                at + 2,
                "a line break before `=>`",
                "an arrow's parameters and its `=>` must be on the same line",
                Some("move `=>` up to the line of the parameters".to_string()),
            );
        }
        let (rest, _) = self.punctuator(i, "=>")?;
        let (rest, body) = cut(self.concise_body(rest))?;
        let kind = ExpressionKind::Arrow(ArrowFunction {
            is_async,
            params,
            body,
        });
        Ok((rest, self.node(kind, start, rest)))
    }

    /// `ArrowParameters : ( FormalParameters )`.
    pub(crate) fn arrow_parameters(
        &self,
        i: &'a str,
    ) -> PResult<'a, Vec<crate::ast::FormalParameter>> {
        let (rest, _) = self.punctuator(i, "(")?;
        let (rest, params) = self.formal_parameters(rest)?;
        let (rest, _) = self.punctuator(rest, ")")?;
        Ok((rest, params))
    }

    /// `ConciseBody : [lookahead ≠ {] AssignmentExpression | { FunctionBody }`.
    pub(crate) fn concise_body(&self, i: &'a str) -> PResult<'a, ArrowBody> {
        if self.at_punct(i, "{") {
            let (rest, block) = self.block(i)?;
            return Ok((rest, ArrowBody::Block(block)));
        }
        let (rest, expression) = self.assignment_expression(i)?;
        Ok((rest, ArrowBody::Expression(Box::new(expression))))
    }

    /// `ConditionalExpression`.
    pub(crate) fn conditional_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (rest, test) = self.binary_expression(i, 1)?;
        if !self.at_punct(rest, "?") {
            return Ok((rest, test));
        }
        let (rest, _) = self.punctuator(rest, "?")?;
        let (rest, consequent) = cut(self.assignment_expression(rest))?;
        let (rest, _) = cut(self.punctuator(rest, ":"))?;
        let (rest, alternate) = cut(self.assignment_expression(rest))?;
        let kind = ExpressionKind::Conditional {
            test: Box::new(test),
            consequent: Box::new(consequent),
            alternate: Box::new(alternate),
        };
        Ok((rest, self.node(kind, start, rest)))
    }

    /// The binary operator at `i` with its precedence, refusing removed
    /// operators (`in`, `satisfies`, bitwise).
    fn binary_operator_at(&self, i: &'a str) -> PResult<'a, Option<(&'static str, u8)>> {
        let at = self.offset(i);
        let level_of = |op: &str| {
            BINARY_LEVELS
                .iter()
                .find(|(_, _, ops)| ops.contains(&op))
                .map(|(_, precedence, ops)| {
                    (
                        ops.iter().copied().find(|o| *o == op).unwrap_or(""),
                        *precedence,
                    )
                })
        };

        if let Some(word) = self.peek_word(i) {
            return match word {
                "instanceof" => Ok((i, level_of("instanceof"))),
                "as" if !self.newline_before(at) => Ok((i, level_of("as"))),
                "in" => self.removed(
                    ErrorCode::In,
                    at,
                    at + 2,
                    "the `in` operator",
                    "`Object.hasOwn(obj, key)`, or a `Map` and `.has(key)`",
                ),
                "satisfies" => self.removed(
                    ErrorCode::Satisfies,
                    at,
                    at + 9,
                    "TypeScript's `satisfies`",
                    "a type annotation on the declaration: `const x: T = …`",
                ),
                _ => Ok((i, None)),
            };
        }

        let Some(punct) = self.peek_punct(i) else {
            return Ok((i, None));
        };
        if matches!(punct, "&" | "|" | "^" | "<<" | ">>" | ">>>") {
            return self.removed(
                ErrorCode::Bitwise,
                at,
                at + punct.len(),
                format!("the bitwise operator `{punct}`"),
                "`Math` functions",
            );
        }
        Ok((i, level_of(punct)))
    }

    /// The binary levels of 2.4 (`ShortCircuitExpression` down to
    /// `ExponentiationExpression`) as one precedence-climbing loop over
    /// [`BINARY_LEVELS`].
    pub(crate) fn binary_expression(
        &self,
        i: &'a str,
        min_precedence: u8,
    ) -> PResult<'a, Expression> {
        let _guard = self.enter(i)?;
        let start = self.offset(i);
        let (mut i, mut left) = self.unary_expression(i)?;
        let mut chain = 0;

        while let (_, Some((op, precedence))) = self.binary_operator_at(i)? {
            if precedence < min_precedence {
                break;
            }
            chain += 1;
            self.check_chain(i, chain)?;
            let op_at = self.offset(i);

            match op {
                "as" => {
                    let (rest, _) = self.keyword(i, "as")?;
                    let (rest, target) = if self.at_word(rest, "const") {
                        let (after, at) = self.keyword(rest, "const")?;
                        (after, AsTarget::Const(self.span(at, at + 5)))
                    } else {
                        let (after, ty) = cut(self.union_type(rest))?;
                        (after, AsTarget::Type(ty))
                    };
                    let kind = ExpressionKind::As {
                        expression: Box::new(left),
                        target,
                    };
                    left = self.node(kind, start, rest);
                    i = rest;
                }
                "instanceof" => {
                    let (rest, _) = self.keyword(i, "instanceof")?;
                    let Some(_) = self.peek_word(rest).filter(|w| !is_reserved(w)) else {
                        let (_, end) = self.describe_token(self.offset(rest));
                        return self.refuse(
                            ErrorCode::InstanceOf,
                            op_at,
                            end,
                            "`instanceof` with something other than a name",
                            "`instanceof` is used only as `e instanceof Error`",
                            Some("error instanceof Error".to_string()),
                        );
                    };
                    let (rest, right) = self.identifier_name(rest)?;
                    let kind = ExpressionKind::InstanceOf {
                        left: Box::new(left),
                        right,
                    };
                    left = self.node(kind, start, rest);
                    i = rest;
                }
                _ => {
                    let Some(operator) = binary_operator(op) else {
                        break;
                    };
                    if operator == BinaryOperator::Exponent && is_unary(&left) {
                        return self.refuse(
                            ErrorCode::Paren,
                            left.span.start,
                            op_at + 2,
                            format!("`{}` before `**`", self.text(left.span.start, left.span.end)),
                            "a unary operator before `**` is ambiguous, so JavaScript requires parentheses",
                            Some(format!("({}) ** …", self.text(left.span.start, left.span.end))),
                        );
                    }
                    if operator == BinaryOperator::Exponent && is_wrapped_await(&left) {
                        return self.refuse(
                            ErrorCode::Paren,
                            left.span.start,
                            op_at + 2,
                            format!("`{}` before `**`", self.text(left.span.start, left.span.end)),
                            "the runtime strips types and parentheses here, leaving `await e ** n`, which JavaScript refuses",
                            Some("put the awaited value in a const first: const v = await e; v ** n".to_string()),
                        );
                    }
                    let (rest, _) = self.punctuator(i, op)?;
                    let next = if operator == BinaryOperator::Exponent {
                        precedence
                    } else {
                        precedence + 1
                    };
                    let (rest, right) = cut(self.binary_expression(rest, next))?;

                    let coalesce = operator == BinaryOperator::Coalesce;
                    let logical = matches!(operator, BinaryOperator::Or | BinaryOperator::And);
                    let mixed = (coalesce && (is_logical(&left, true) || is_logical(&right, true)))
                        || (logical && (is_logical(&left, false) || is_logical(&right, false)));
                    if mixed {
                        return self.refuse(
                            ErrorCode::Paren,
                            left.span.start,
                            right.span.end,
                            "`??` mixed with `||` or `&&` without parentheses",
                            "JavaScript does not allow `??` next to `||` or `&&` unless one side is in parentheses",
                            Some("put parentheses around one side: `(a ?? b) || c`".to_string()),
                        );
                    }

                    let kind = ExpressionKind::Binary {
                        operator,
                        left: Box::new(left),
                        right: Box::new(right),
                    };
                    left = self.node(kind, start, rest);
                    i = rest;
                }
            }
        }
        Ok((i, left))
    }

    /// `UnaryExpression`, with `AwaitExpression` and the refusals of the
    /// removed unary operators.
    pub(crate) fn unary_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let _guard = self.enter(i)?;
        let start = self.offset(i);

        if let Some(word) = self.peek_word(i) {
            match word {
                "typeof" | "await" => {
                    let (rest, _) =
                        self.keyword(i, if word == "typeof" { "typeof" } else { "await" })?;
                    let (rest, argument) = cut(self.unary_expression(rest))?;
                    let kind = if word == "typeof" {
                        ExpressionKind::Unary {
                            operator: UnaryOperator::Typeof,
                            argument: Box::new(argument),
                        }
                    } else {
                        ExpressionKind::Await(Box::new(argument))
                    };
                    return Ok((rest, self.node(kind, start, rest)));
                }
                "delete" => {
                    return self.removed(
                        ErrorCode::Delete,
                        start,
                        start + 6,
                        "the `delete` operator",
                        "build a new object without the key",
                    );
                }
                "void" => {
                    return self.removed(
                        ErrorCode::Void,
                        start,
                        start + 4,
                        "the `void` operator",
                        "`await` the call, or write `undefined`",
                    );
                }
                "yield" => {
                    return self.removed(
                        ErrorCode::Generator,
                        start,
                        start + 5,
                        "`yield`",
                        "a loop",
                    );
                }
                _ => {}
            }
        }

        if let Some(punct) = self.peek_punct(i) {
            let operator = match punct {
                "+" => Some(UnaryOperator::Plus),
                "-" => Some(UnaryOperator::Minus),
                "!" => Some(UnaryOperator::Not),
                _ => None,
            };
            if let Some(operator) = operator {
                let (rest, _) = self.punctuator(i, punct)?;
                let (rest, argument) = cut(self.unary_expression(rest))?;
                let kind = ExpressionKind::Unary {
                    operator,
                    argument: Box::new(argument),
                };
                return Ok((rest, self.node(kind, start, rest)));
            }
            if punct == "++" || punct == "--" {
                let (rest, _) = self.punctuator(i, punct)?;
                let (rest, argument) = cut(self.unary_expression(rest))?;
                let kind = ExpressionKind::Update {
                    operator: if punct == "++" {
                        UpdateOperator::Increment
                    } else {
                        UpdateOperator::Decrement
                    },
                    prefix: true,
                    argument: Box::new(argument),
                };
                return Ok((rest, self.node(kind, start, rest)));
            }
            if punct == "~" {
                return self.removed(
                    ErrorCode::Bitwise,
                    start,
                    start + 1,
                    "the bitwise operator `~`",
                    "`Math` functions",
                );
            }
            if punct == "<" {
                return self.removed(
                    ErrorCode::TypeArgs,
                    start,
                    start + 1,
                    "`<…>` before an expression (a type assertion or a generic arrow function)",
                    "drop `<…>`; write `value as T` for an assertion",
                );
            }
        }

        self.update_expression(i)
    }

    /// `UpdateExpression`: a `LeftHandSideExpression` with an optional
    /// postfix `++` / `--` on the same line (G2).
    pub(crate) fn update_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (rest, expression) = self.left_hand_side_expression(i)?;
        let at = self.offset(rest);
        match self.peek_punct(rest) {
            Some(op @ ("++" | "--")) if !self.newline_before(at) => {
                let (rest, _) = self.punctuator(rest, op)?;
                let kind = ExpressionKind::Update {
                    operator: if op == "++" {
                        UpdateOperator::Increment
                    } else {
                        UpdateOperator::Decrement
                    },
                    prefix: false,
                    argument: Box::new(expression),
                };
                Ok((rest, self.node(kind, start, rest)))
            }
            _ => Ok((rest, expression)),
        }
    }

    /// `LeftHandSideExpression`: `MemberExpression`, `CallExpression` and
    /// `OptionalExpression` as one loop over member, call and optional-chain
    /// links, with the refusals of tagged templates, optional calls and type
    /// arguments.
    pub(crate) fn left_hand_side_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (mut i, mut expression) = if self.at_word(i, "new") {
            self.new_expression(i)?
        } else {
            self.primary_expression(i)?
        };
        let mut links = 0;

        loop {
            let at = self.offset(i);
            if i.starts_with('`') {
                return self.removed(
                    ErrorCode::Tagged,
                    start,
                    at + 1,
                    "a tagged template (a template right after an expression)",
                    "a normal call with a template argument: `f(`…`)`",
                );
            }
            match self.peek_punct(i) {
                Some(".") => {
                    let (rest, _) = self.punctuator(i, ".")?;
                    let (rest, property) = self.member_name(rest)?;
                    let kind = ExpressionKind::Member {
                        object: Box::new(expression),
                        property,
                        optional: false,
                    };
                    expression = self.node(kind, start, rest);
                    i = rest;
                }
                Some("?.") => {
                    let (rest, _) = self.punctuator(i, "?.")?;
                    let next = self.offset(rest);
                    if self.at_punct(rest, "(") {
                        return self.refuse(
                            ErrorCode::OptCall,
                            at,
                            next + 1,
                            "an optional call `?.()`",
                            "a member either exists or it does not; the checker has to know which method is called",
                            Some("call it directly: `item.name()` (read the symbol with ReadCodeDocs if unsure)".to_string()),
                        );
                    }
                    if rest.starts_with('`') {
                        return self.removed(
                            ErrorCode::Tagged,
                            start,
                            next + 1,
                            "a tagged template after `?.`",
                            "a normal call",
                        );
                    }
                    if self.at_punct(rest, "[") {
                        let (rest, index) = self.member_index(rest)?;
                        let kind = ExpressionKind::Index {
                            object: Box::new(expression),
                            index: Box::new(index),
                            optional: true,
                        };
                        expression = self.node(kind, start, rest);
                        i = rest;
                    } else {
                        let (rest, property) = self.member_name(rest)?;
                        let kind = ExpressionKind::Member {
                            object: Box::new(expression),
                            property,
                            optional: true,
                        };
                        expression = self.node(kind, start, rest);
                        i = rest;
                    }
                }
                Some("[") => {
                    let (rest, index) = self.member_index(i)?;
                    let kind = ExpressionKind::Index {
                        object: Box::new(expression),
                        index: Box::new(index),
                        optional: false,
                    };
                    expression = self.node(kind, start, rest);
                    i = rest;
                }
                Some("(") => {
                    let (rest, arguments) = self.arguments(i)?;
                    let kind = ExpressionKind::Call {
                        callee: Box::new(expression),
                        arguments,
                    };
                    expression = self.node(kind, start, rest);
                    i = rest;
                }
                Some("!") if !self.newline_before(at) => {
                    let (rest, _) = self.punctuator(i, "!")?;
                    expression =
                        self.node(ExpressionKind::NonNull(Box::new(expression)), start, rest);
                    i = rest;
                }
                Some("<") if self.adjacent(at) && ends_with_name_or_bracket(&expression) => {
                    self.refuse_call_type_arguments(i, start)?;
                    break;
                }
                _ => break,
            }
            links += 1;
            self.check_chain(i, links)?;
        }
        Ok((i, expression))
    }

    /// E-TYPEARGS when `<` directly after a name, `)` or `]` reads as a
    /// `TypeArgumentList` followed by `(` or a template. Otherwise returns
    /// and the `<` is a comparison (and G4 decides).
    fn refuse_call_type_arguments(&self, i: &'a str, start: usize) -> Result<(), nom::Err<PError>> {
        let reading = self.type_arguments(i);
        if let Ok((rest, _)) = reading
            && (self.at_punct(rest, "(") || rest.starts_with('`'))
        {
            let end = self.end_of(rest);
            return Err(self.fatal(
                ErrorCode::TypeArgs,
                self.offset(i),
                end,
                format!("type arguments `{}` on a call", self.text(self.offset(i), end)),
                "it is not part of this language: TypeScript and JavaScript read `f<T>(x)` differently",
                Some("drop `<…>`".to_string()),
            ));
        }
        let _ = start;
        Ok(())
    }

    /// The `IdentifierName` after `.` or `?.`, on the same line (G2-like) and
    /// not a G7 name.
    fn member_name(&self, i: &'a str) -> PResult<'a, Ident> {
        let at = self.offset(i);
        if self.newline_before(at) && self.peek_word(i).is_some() {
            let dot = self.previous_end(at).saturating_sub(1);
            return self.refuse(
                ErrorCode::LineBreak,
                dot,
                at,
                "a line break between `.` and the property name",
                "a property name stays on the line of its `.` (put a line break before the `.` instead)",
                Some("write `macro\n  .tasks` rather than `macro.\n  tasks`".to_string()),
            );
        }
        if i.starts_with('#') {
            let at = self.offset(i);
            return self.removed(
                ErrorCode::Class,
                at,
                at + 1,
                "a private name `#…`",
                "a plain object property",
            );
        }
        let (rest, name) = cut(self.identifier_name(i))?;
        self.check_property_name(
            &name.name,
            name.span.start,
            name.span.end,
            &format!("`.{}`", name.name),
        )?;
        Ok((rest, name))
    }

    /// `[ Expression ]` after an expression (G7 checked for string keys).
    fn member_index(&self, i: &'a str) -> PResult<'a, Expression> {
        let (rest, _) = self.punctuator(i, "[")?;
        let (rest, index) = cut(self.expression(rest))?;
        let (rest, _) = cut(self.punctuator(rest, "]"))?;
        self.check_literal_key(&index)?;
        Ok((rest, index))
    }

    /// G7 for a string (or plain template) key inside `[ ]`.
    pub(crate) fn check_literal_key(&self, key: &Expression) -> Result<(), nom::Err<PError>> {
        // `x[("__proto__")]` names the same property as `x["__proto__"]`:
        // look through parentheses, `!` and `as`.
        let mut inner = key;
        while let ExpressionKind::Paren(next)
        | ExpressionKind::NonNull(next)
        | ExpressionKind::As {
            expression: next, ..
        } = &inner.kind
        {
            inner = next;
        }
        let value = match &inner.kind {
            ExpressionKind::String(value) => value.to_string_lossy(),
            ExpressionKind::Template(template) if template.expressions.is_empty() => template
                .quasis
                .first()
                .map(|q| q.cooked.to_string_lossy())
                .unwrap_or_default(),
            _ => return Ok(()),
        };
        self.check_property_name(
            &value,
            key.span.start,
            key.span.end,
            &format!("`[{}]`", self.text(key.span.start, key.span.end)),
        )
    }

    /// `new IdentifierReference TypeArguments opt Arguments`, for `Date`,
    /// `Map`, `Set` and `Error` only (G8).
    pub(crate) fn new_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (rest, _) = self.keyword(i, "new")?;
        let callee_at = self.offset(rest);
        let (_, callee_end) = self.describe_token(callee_at);

        let name = self.peek_word(rest).filter(|w| !is_reserved(w));
        let simple = name.is_some_and(|word| {
            let after = rest.get(word.len()..).unwrap_or("");
            NEW_NAMES.contains(&word) && !after.trim_start().starts_with(['.', '['])
        });
        if !simple {
            let found = match name {
                Some(word) => format!("`new {word}`"),
                None => format!("`new` followed by {}", self.describe_token(callee_at).0),
            };
            let write = match name {
                Some("Macro") => "use the `macro` that main receives",
                Some("Promise") => "use an `async` function and `await`",
                Some("Function" | "Proxy") => "this is not available",
                _ => "build a plain object, or use one of those four",
            };
            return self.refuse(
                ErrorCode::New,
                start,
                callee_end,
                found,
                "only `new Date(…)`, `new Map(…)`, `new Set(…)` and `new Error(…)` are available",
                Some(write.to_string()),
            );
        }

        let (rest, callee) = self.identifier_name(rest)?;
        let (rest, type_arguments) = if rest.starts_with('<') {
            cut(self.type_arguments(rest))?
        } else {
            (rest, Vec::new())
        };
        if !self.at_punct(rest, "(") {
            return self.refuse(
                ErrorCode::Syntax,
                start,
                callee.span.end,
                format!("`new {}` without arguments", callee.name),
                "`new` is always followed by an argument list",
                Some(format!("new {}()", callee.name)),
            );
        }
        let (rest, arguments) = self.arguments(rest)?;
        let kind = ExpressionKind::New {
            callee,
            type_arguments,
            arguments,
        };
        Ok((rest, self.node(kind, start, rest)))
    }

    /// `Arguments : ( ArgumentList opt ,opt )`.
    pub(crate) fn arguments(&self, i: &'a str) -> PResult<'a, Vec<Argument>> {
        let (mut rest, _) = self.punctuator(i, "(")?;
        let mut arguments = Vec::new();
        loop {
            if self.at_punct(rest, ")") {
                break;
            }
            let start = self.offset(rest);
            if self.at_punct(rest, "...") {
                let (after, _) = self.punctuator(rest, "...")?;
                let (after, argument) = cut(self.assignment_expression(after))?;
                arguments.push(Argument::Spread {
                    argument,
                    span: self.span(start, self.end_of(after)),
                });
                rest = after;
            } else {
                let (after, argument) = cut(self.assignment_expression(rest))?;
                arguments.push(Argument::Expression(argument));
                rest = after;
            }
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, ")") {
                return self.unexpected(rest, "`,` or `)`");
            }
        }
        let (rest, _) = self.punctuator(rest, ")")?;
        Ok((rest, arguments))
    }

    /// `PrimaryExpression`, with the refusals of the removed primary forms.
    pub(crate) fn primary_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let first = i.chars().next();

        match first {
            Some('/') => {
                let (rest, (pattern, flags, _)) = self.regular_expression_literal(i)?;
                return Ok((
                    rest,
                    self.node(ExpressionKind::Regex { pattern, flags }, start, rest),
                ));
            }
            Some('`') => {
                let (rest, (template, _)) = self.template_literal(i)?;
                return Ok((
                    rest,
                    self.node(ExpressionKind::Template(template), start, rest),
                ));
            }
            Some('"' | '\'') => {
                let (rest, (value, _)) = self.string_literal(i)?;
                return Ok((rest, self.node(ExpressionKind::String(value), start, rest)));
            }
            Some(ch)
                if ch.is_ascii_digit()
                    || (ch == '.'
                        && i.get(1..)
                            .is_some_and(|t| t.starts_with(|c: char| c.is_ascii_digit()))) =>
            {
                let (rest, (value, _)) = self.numeric_literal(i)?;
                return Ok((rest, self.node(ExpressionKind::Number(value), start, rest)));
            }
            Some('[') => return self.array_literal(i),
            Some('{') => return self.object_literal(i),
            Some('(') => return self.parenthesized_expression(i),
            Some('@') => {
                return self.removed(
                    ErrorCode::Decorator,
                    start,
                    start + 1,
                    "a decorator `@`",
                    "call the function directly",
                );
            }
            Some('#') => {
                return self.removed(
                    ErrorCode::Class,
                    start,
                    start + 1,
                    "a private name `#…`",
                    "a plain object property",
                );
            }
            _ => {}
        }

        let Some(word) = self.peek_word(i) else {
            return self.expected(i, "an expression");
        };
        let end = start + word.len();
        match word {
            "true" | "false" => {
                let (rest, _) = self.identifier_name(i)?;
                Ok((rest, self.node(ExpressionKind::Boolean(word == "true"), start, rest)))
            }
            "null" => {
                let (rest, _) = self.identifier_name(i)?;
                Ok((rest, self.node(ExpressionKind::Null, start, rest)))
            }
            "this" => self.refuse(
                ErrorCode::This,
                start,
                end,
                "`this`",
                "there are no classes or methods, so `this` means nothing here",
                Some("pass the value as a parameter".to_string()),
            ),
            "class" | "super" => self.refuse(
                ErrorCode::Class,
                start,
                end,
                format!("`{word}`"),
                "classes are not part of this language",
                Some("use plain objects and functions".to_string()),
            ),
            "function" => self.function_expression(i, start),
            "import" => self.refuse(
                ErrorCode::Import,
                start,
                end,
                "an import",
                "an SDK program can reach only `macro`, `session`, `execution` and `module`",
                Some("put code that needs a library in the `module` argument and call it as `await module.render(data)`".to_string()),
            ),
            word if is_reserved(word) => self.refuse(
                ErrorCode::Syntax,
                start,
                end,
                format!("`{word}`, which cannot start an expression"),
                "a reserved word is not a value",
                None,
            ),
            _ => {
                let (rest, name) = self.identifier_name(i)?;
                Ok((rest, self.node(ExpressionKind::Identifier(name), start, rest)))
            }
        }
    }

    /// `ParenthesizedExpression : ( Expression )`.
    pub(crate) fn parenthesized_expression(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (rest, _) = self.punctuator(i, "(")?;
        if self.at_punct(rest, ")") {
            return self.unexpected(rest, "an expression");
        }
        let (rest, inner) = cut(self.expression(rest))?;
        if !self.at_punct(rest, ")") {
            return self.unexpected(rest, "`)`");
        }
        let (rest, _) = self.punctuator(rest, ")")?;
        Ok((
            rest,
            self.node(ExpressionKind::Paren(Box::new(inner)), start, rest),
        ))
    }

    /// `ArrayLiteral : [ ElementList opt ,opt ]` (no holes).
    pub(crate) fn array_literal(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "[")?;
        let mut elements = Vec::new();
        loop {
            if self.at_punct(rest, "]") {
                break;
            }
            let at = self.offset(rest);
            if self.at_punct(rest, ",") {
                return self.refuse(
                    ErrorCode::Syntax,
                    at,
                    at + 1,
                    "a hole in an array (`,` with no element)",
                    "a hole is not `undefined` to every array method",
                    Some("write `undefined` or `null` in the gap".to_string()),
                );
            }
            if self.at_punct(rest, "...") {
                let (after, _) = self.punctuator(rest, "...")?;
                let (after, argument) = cut(self.assignment_expression(after))?;
                elements.push(ArrayElement::Spread {
                    argument,
                    span: self.span(at, self.end_of(after)),
                });
                rest = after;
            } else {
                let (after, element) = cut(self.assignment_expression(rest))?;
                elements.push(ArrayElement::Expression(element));
                rest = after;
            }
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, "]") {
                return self.unexpected(rest, "`,` or `]`");
            }
        }
        let (rest, _) = self.punctuator(rest, "]")?;
        Ok((
            rest,
            self.node(ExpressionKind::Array(elements), start, rest),
        ))
    }

    /// `ObjectLiteral : { PropertyDefinitionList opt ,opt }`.
    pub(crate) fn object_literal(&self, i: &'a str) -> PResult<'a, Expression> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "{")?;
        let mut properties = Vec::new();
        loop {
            if self.at_punct(rest, "}") {
                break;
            }
            let (after, property) = self.property_definition(rest)?;
            properties.push(property);
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, "}") {
                return self.unexpected(rest, "`,` or `}`");
            }
        }
        let (rest, _) = self.punctuator(rest, "}")?;
        Ok((
            rest,
            self.node(ExpressionKind::Object(properties), start, rest),
        ))
    }

    /// `PropertyDefinition`, refusing methods, getters and setters (E-METHOD)
    /// and banned keys (G7).
    pub(crate) fn property_definition(&self, i: &'a str) -> PResult<'a, PropertyDefinition> {
        let start = self.offset(i);
        let method = |end: usize| -> PResult<'a, PropertyDefinition> {
            self.refuse(
                ErrorCode::Method,
                start,
                end,
                "a method, getter or setter in an object literal",
                "an object the program makes holds values, never code",
                Some("compute the value first and store it: `{ total: sum(items) }`".to_string()),
            )
        };

        if self.at_punct(i, "...") {
            let (rest, _) = self.punctuator(i, "...")?;
            let (rest, argument) = cut(self.assignment_expression(rest))?;
            let span = self.span(start, self.end_of(rest));
            return Ok((rest, PropertyDefinition::Spread { argument, span }));
        }
        if self.at_punct(i, "*") {
            return method(start + 1);
        }

        let (rest, key) = if self.at_punct(i, "[") {
            let (rest, _) = self.punctuator(i, "[")?;
            let (rest, expression) = cut(self.assignment_expression(rest))?;
            let (rest, _) = cut(self.punctuator(rest, "]"))?;
            self.check_literal_key(&expression)?;
            let span = self.span(start, self.end_of(rest));
            (
                rest,
                PropertyName::Computed {
                    expression: Box::new(expression),
                    span,
                },
            )
        } else {
            let word = self.peek_word(i);
            if let Some(word @ ("get" | "set" | "async")) = word {
                let after = i.get(word.len()..).unwrap_or("");
                let (after, ()) = self.ws(after)?;
                let next = after.chars().next();
                let starts_key = self.peek_word(after).is_some()
                    || matches!(next, Some('"' | '\'' | '[' | '*'))
                    || next.is_some_and(|c| c.is_ascii_digit());
                if starts_key {
                    return method(self.offset(after));
                }
            }
            let (rest, key) = cut(self.literal_property_name(i))?;

            if let LiteralPropertyName::Identifier(name) = &key
                && (self.at_punct(rest, ",") || self.at_punct(rest, "}"))
            {
                if is_reserved(&name.name) {
                    return self.refuse(
                        ErrorCode::Syntax,
                        name.span.start,
                        name.span.end,
                        format!("`{}` as a shorthand property", name.name),
                        "a shorthand property names a variable, and a reserved word is not one",
                        Some(format!("{}: value", name.name)),
                    );
                }
                return Ok((rest, PropertyDefinition::Shorthand(name.clone())));
            }
            if self.at_punct(rest, "=") {
                let at = self.offset(rest);
                return self.refuse(
                    ErrorCode::Syntax,
                    at,
                    at + 1,
                    "`=` in an object literal",
                    "an object literal pairs keys and values with `:`",
                    Some("name: value".to_string()),
                );
            }
            (rest, PropertyName::Literal(key))
        };

        if self.at_punct(rest, "(") || rest.starts_with('<') {
            return method(self.offset(rest));
        }
        let (rest, _) = cut(self.punctuator(rest, ":"))?;
        let (rest, value) = cut(self.assignment_expression(rest))?;
        let span = self.span(start, self.end_of(rest));
        Ok((rest, PropertyDefinition::Property { key, value, span }))
    }
}
