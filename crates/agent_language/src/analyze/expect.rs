//! Checking a value against an expected kind: `⊑`, fresh literals (3.1), and
//! pending bindings fixed by being passed where a kind is expected (K-PENDING).

use std::collections::BTreeMap;

use super::Analyzer;
use super::annot::property_name;
use super::expr::strip_parens;
use super::messages::describe;
use super::scope::{Decision, Slot};
use crate::ast::{ArrayElement, Expression, ExpressionKind, PropertyDefinition, PropertyName};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::Kind;

/// What a value was expected for, which decides the error a misfit reports.
#[derive(Clone, Debug)]
pub(super) enum Expectation {
    /// An argument to a user function (K-CALL): E-ARG.
    Argument {
        function: String,
        parameter: String,
        position: usize,
        declared: Span,
        annotated: bool,
    },
    /// What a built-in passes to a callback parameter (K-CALLBACK): E-ARG.
    Callback {
        method: String,
        parameter: String,
        position: usize,
    },
    /// The initializer of an annotated declaration (K-BIND-T): E-MIXED.
    Annotated { name: String },
    /// A write to a binding (K-ASSIGN): E-KIND.
    Assigned { name: String, holds: Holds },
    /// A value pushed or written into a list or record (K-LISTCALL, K-ASSIGN-M): E-KIND.
    Stored { target: String, holds: Holds },
    /// A `return` under a declared result type (K-FN): E-RETURNTYPE.
    Returned,
    /// A parameter default (K-FN): E-KIND.
    Default { parameter: String },
    /// A callback's result where the built-in needs a kind (`reduce`): E-ARG.
    CallbackResult { method: String },
}

/// Where a binding's kind came from, for E-KIND messages.
#[derive(Clone, Debug)]
pub(super) enum Holds {
    Declared(Span),
    Decided(Decision),
}

impl Holds {
    fn words(&self) -> String {
        match self {
            Holds::Declared(span) => format!("declared at {}:{}", span.line, span.col),
            Holds::Decided(decision) => {
                format!(
                    "decided at {}:{}, {}",
                    decision.at.line, decision.at.col, decision.how
                )
            }
        }
    }
}

impl Analyzer<'_> {
    /// Checks that `expression` fits `expected`: a fresh array or object
    /// literal element by element, a pending name by fixing it, anything else
    /// by `⊑`. Returns whether it fits (a misfit is reported).
    pub(super) fn expect(
        &mut self,
        expression: &Expression,
        expected: &Kind,
        why: &Expectation,
    ) -> bool {
        let inner = strip_parens(expression);

        match (&inner.kind, expected) {
            (ExpressionKind::Array(elements), Kind::List(element)) => {
                return self.fresh_list(elements, element, why);
            }
            (ExpressionKind::Array(elements), Kind::Tuple(positions))
                if elements.len() == positions.len()
                    && elements
                        .iter()
                        .all(|element| matches!(element, ArrayElement::Expression(_))) =>
            {
                let mut ok = true;
                for (element, position) in elements.iter().zip(positions.iter()) {
                    if let ArrayElement::Expression(element) = element {
                        ok &= self.expect(element, position, why);
                    }
                }
                return ok;
            }
            (ExpressionKind::Object(properties), Kind::Record(fields)) => {
                return self.fresh_record(properties, fields, why);
            }
            _ => {}
        }

        // A pending binding is fixed to the expected kind, never to `Empty`:
        // a binding holding `Empty` could be viewed as a list and as data.
        if let Some((id, start)) = self.pending_binding(inner)
            && start.fits(expected)
            && *expected != Kind::Empty
        {
            {
                let how = match why {
                    Expectation::Argument { function, .. } => {
                        format!("where it was passed to `{function}`")
                    }
                    _ => "where it was given a kind".to_string(),
                };
                let at = inner.span;
                self.scopes.set_slot(
                    id,
                    Slot::Value {
                        kind: expected.clone(),
                        decided: Some(Decision { at, how }),
                    },
                );
                return true;
            }
        }

        let Some(kind) = self.value(expression) else {
            return false;
        };

        if kind.fits(expected) || (*expected == Kind::Opaque && passable_to_the_sdk(&kind)) {
            return true;
        }

        self.misfit(expression, &kind, expected, why);
        false
    }

    /// A fresh array literal where `List(element)` is expected.
    fn fresh_list(&mut self, elements: &[ArrayElement], element: &Kind, why: &Expectation) -> bool {
        let mut ok = true;

        for item in elements {
            match item {
                ArrayElement::Expression(expression) => ok &= self.expect(expression, element, why),
                ArrayElement::Spread { argument, .. } => {
                    let Some(contributed) = self.spread_elements(argument) else {
                        ok = false;
                        continue;
                    };
                    for kind in contributed {
                        if !kind.fits(element) {
                            self.misfit(
                                argument,
                                &Kind::list(kind),
                                &Kind::list(element.clone()),
                                why,
                            );
                            ok = false;
                            break;
                        }
                    }
                }
            }
        }

        ok
    }

    /// A fresh object literal where `Record{…}` is expected.
    fn fresh_record(
        &mut self,
        properties: &[PropertyDefinition],
        fields: &BTreeMap<String, Kind>,
        why: &Expectation,
    ) -> bool {
        let mut ok = true;

        for property in properties {
            match property {
                PropertyDefinition::Shorthand(ident) => {
                    let expression = Expression {
                        kind: ExpressionKind::Identifier(ident.clone()),
                        span: ident.span,
                    };
                    ok &= self.field(&expression, fields.get(&ident.name), why);
                }
                PropertyDefinition::Property {
                    key: PropertyName::Literal(name),
                    value,
                    ..
                } => {
                    ok &= self.field(value, fields.get(&property_name(name)), why);
                }
                // A computed key or a spread is checked as an ordinary object.
                PropertyDefinition::Property {
                    key: PropertyName::Computed { .. },
                    span,
                    ..
                }
                | PropertyDefinition::Spread { span, .. } => {
                    let whole = Expression {
                        kind: ExpressionKind::Object(vec![property.clone()]),
                        span: *span,
                    };
                    match self.value(&whole) {
                        Some(kind) if kind.is_data_like() => {}
                        Some(kind) => {
                            self.misfit(&whole, &kind, &Kind::Data, why);
                            ok = false;
                        }
                        None => ok = false,
                    }
                }
            }
        }

        ok
    }

    /// One field of a fresh record: a listed field fits its kind, an unlisted one is data.
    fn field(&mut self, value: &Expression, expected: Option<&Kind>, why: &Expectation) -> bool {
        match expected {
            Some(kind) => self.expect(value, kind, why),
            None => self.expect(value, &Kind::Data, why),
        }
    }

    /// Reports a value that does not fit where it was expected.
    pub(super) fn misfit(
        &mut self,
        expression: &Expression,
        actual: &Kind,
        expected: &Kind,
        why: &Expectation,
    ) {
        let text = self.text(expression.span);
        let actual_words = describe(actual);

        match why {
            Expectation::Argument {
                function,
                parameter,
                position,
                declared,
                annotated,
            } => {
                let holds = if *annotated {
                    format!("is {}", describe(expected))
                } else {
                    "has no type and so is plain data".to_string()
                };
                let write = if *annotated {
                    format!("pass {} as `{parameter}`", describe(expected))
                } else {
                    format!(
                        "give `{parameter}` the type it holds: `{parameter}: {}`",
                        type_text(actual)
                    )
                };
                self.error(
                    ErrorCode::Arg,
                    expression.span,
                    format!(
                        "{} passed to `{function}`, whose {} parameter `{parameter}` {holds} (declared at {}:{})",
                        describe(actual),
                        ordinal(*position),
                        declared.line,
                        declared.col
                    ),
                    "a parameter's type tells the checker what it holds",
                    Some(write),
                );
            }
            Expectation::Callback {
                method,
                parameter,
                position,
            } => {
                self.error(
                    ErrorCode::Arg,
                    expression.span,
                    format!(
                        "`{method}` passes {} as the {} argument, but `{parameter}` is declared as {}",
                        describe(actual),
                        ordinal(*position),
                        describe(expected)
                    ),
                    "a callback's parameters must accept what the built-in method passes",
                    Some(format!(
                        "declare `{parameter}: {}`, or leave it without a type",
                        type_text(actual)
                    )),
                );
            }
            Expectation::Annotated { name } => {
                let lists = matches!(actual, Kind::List(_) | Kind::Tuple(_))
                    && matches!(expected, Kind::List(_));
                let why_text = if lists {
                    "an array is shared by every name that holds it, so it keeps the kind it was made with"
                } else {
                    "a value is an SDK object or plain data, never either"
                };
                let write = if lists {
                    format!(
                        "build a new list: `const {name}: {} = [...{text}];`",
                        type_text(expected)
                    )
                } else {
                    format!(
                        "declare `{name}` with what it holds: `{name}: {}`",
                        type_text(actual)
                    )
                };
                self.error(
                    ErrorCode::Mixed,
                    expression.span,
                    format!(
                        "{actual_words} given to `{name}`, declared as {}",
                        describe(expected)
                    ),
                    why_text,
                    Some(write),
                );
            }
            Expectation::Assigned { name, holds } => {
                let write = match (actual, expected) {
                    (Kind::Obj(_), Kind::Obj(_)) => format!(
                        "declare it with both classes: `let {name}: {} | {}`",
                        type_text(expected),
                        type_text(actual)
                    ),
                    _ => "use a second variable for it".to_string(),
                };
                self.error(
                    ErrorCode::Kind,
                    expression.span,
                    format!(
                        "{actual_words} assigned to `{name}`, which holds {} ({})",
                        describe(expected),
                        holds.words()
                    ),
                    "a variable keeps one kind of value",
                    Some(write),
                );
            }
            Expectation::Stored { target, holds } => {
                let write = match actual {
                    Kind::Obj(receivers) if receivers.len() == 1 => {
                        let class = type_text(actual);
                        let mut plural: String =
                            class.chars().take(1).flat_map(char::to_lowercase).collect();
                        plural.push_str(class.get(1..).unwrap_or(""));
                        plural.push('s');
                        format!(
                            "push the data you need (`{target}.push({{ id: {text}.id }})`), or use a second array for {plural}: `const {plural}: {class}[] = [];`"
                        )
                    }
                    Kind::Obj(_) => format!(
                        "push the data you need (`{target}.push({{ id: {text}.id }})`), or use a second array: `const items: ({})[] = [];`",
                        type_text(actual)
                    ),
                    _ => "use a second array for it".to_string(),
                };
                self.error(
                    ErrorCode::Kind,
                    expression.span,
                    format!(
                        "{actual_words} pushed into `{target}`, which holds {} ({})",
                        describe(expected),
                        holds.words()
                    ),
                    "an array holds SDK objects or plain data, not both",
                    Some(write),
                );
            }
            Expectation::Returned => {
                self.error(
                    ErrorCode::ReturnType,
                    expression.span,
                    format!(
                        "returns {} where the result type says {}",
                        describe(actual),
                        describe(expected)
                    ),
                    "a declared result type is checked at every `return`",
                    Some(format!("change the result type to `{}`", type_text(actual))),
                );
            }
            Expectation::Default { parameter } => {
                self.error(
                    ErrorCode::Kind,
                    expression.span,
                    format!("{actual_words} as the default of `{parameter}`"),
                    "a parameter's default is plain data that fits its type",
                    Some(format!(
                        "give `{parameter}` a type and pass the value instead"
                    )),
                );
            }
            Expectation::CallbackResult { method } => {
                self.error(
                    ErrorCode::Arg,
                    expression.span,
                    format!(
                        "the callback of `{method}` returns {} where {} is kept",
                        describe(actual),
                        describe(expected)
                    ),
                    "the value a callback returns must fit what the method carries on",
                    Some("return the same kind as the initial value".to_string()),
                );
            }
        }
    }
}

/// Whether a value may stand where the table expects `Opaque`: anything an
/// SDK method takes (K-SDKCALL's arguments). A value held as `Opaque` is
/// only passed back to the SDK or dropped, so what it is beyond that cannot
/// matter (a routine knob's `value` is data for one knob type and a handle
/// for another).
fn passable_to_the_sdk(kind: &Kind) -> bool {
    kind.is_data_like()
        || matches!(
            kind,
            Kind::Obj(_) | Kind::List(_) | Kind::Tuple(_) | Kind::Record(_) | Kind::Opaque
        )
}

/// "first", "second", … for parameter positions (from 0).
pub(super) fn ordinal(position: usize) -> String {
    const NAMES: [&str; 6] = ["first", "second", "third", "fourth", "fifth", "sixth"];
    NAMES
        .get(position)
        .map(|name| (*name).to_string())
        .unwrap_or_else(|| format!("{}th", position + 1))
}

/// A kind written as a type annotation: `Task`, `Task | Document`, `Task[]`.
pub(super) fn type_text(kind: &Kind) -> String {
    match kind {
        Kind::Obj(receivers) => receivers
            .iter()
            .map(|receiver| receiver.replace('.', "_"))
            .collect::<Vec<_>>()
            .join(" | "),
        Kind::List(element) => match element.as_ref() {
            Kind::Obj(receivers) if receivers.len() > 1 => format!("({})[]", type_text(element)),
            other => format!("{}[]", type_text(other)),
        },
        Kind::Tuple(positions) => format!(
            "[{}]",
            positions
                .iter()
                .map(type_text)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Kind::Promise(inner) => format!("Promise<{}>", type_text(inner)),
        Kind::Stream(inner) => format!("AsyncIterable<{}>", type_text(inner)),
        Kind::Record(fields) => format!(
            "{{ {} }}",
            fields
                .iter()
                .map(|(name, kind)| format!("{name}: {}", type_text(kind)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        Kind::Nil => "null".to_string(),
        Kind::Num => "number".to_string(),
        Kind::Unknown => "unknown".to_string(),
        _ => "string".to_string(),
    }
}
