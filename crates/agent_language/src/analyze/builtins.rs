//! K-BUILTIN: the S2 built-in names in their listed forms.

use super::Analyzer;
use super::call::{CallbackArgs, argument_span};
use super::expr::strip_parens;
use crate::ast::{Argument, ArrayElement, Expression, ExpressionKind, Ident};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::Kind;

/// Every S2 name.
const BUILTIN_NAMES: [&str; 24] = [
    "undefined",
    "NaN",
    "Infinity",
    "Promise",
    "JSON",
    "Object",
    "Array",
    "Math",
    "Number",
    "String",
    "Boolean",
    "parseInt",
    "parseFloat",
    "isNaN",
    "isFinite",
    "encodeURIComponent",
    "decodeURIComponent",
    "encodeURI",
    "decodeURI",
    "Date",
    "Map",
    "Set",
    "Error",
    "console",
];

/// The `Math` functions S2 lists.
const MATH_FUNCTIONS: [&str; 19] = [
    "abs", "ceil", "floor", "round", "trunc", "sign", "min", "max", "pow", "sqrt", "cbrt", "log",
    "log2", "log10", "exp", "hypot", "random", "PI", "E",
];

/// How a built-in treats its arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Accepts {
    /// Data-like only.
    Data,
    /// Data-like or `Raw` (`Number`, `JSON.stringify`).
    DataOrRaw,
    /// Data-like, `Raw` or `Unknown` (`String`, `console.log`).
    Printable,
    /// Any value kind (`Boolean`, `Array.isArray`).
    AnyValue,
}

impl Analyzer<'_> {
    /// Whether a name, not declared in the program, is an S2 built-in.
    pub(super) fn is_builtin(&self, name: &str) -> bool {
        BUILTIN_NAMES.contains(&name) && self.scopes.resolve(name).is_none()
    }

    /// K-NAME on a built-in: only `undefined`, `NaN` and `Infinity` are values.
    pub(super) fn builtin_value(&mut self, ident: &Ident) -> Option<Kind> {
        match ident.name.as_str() {
            "undefined" => Some(Kind::Nil),
            "NaN" | "Infinity" => Some(Kind::Num),
            name if BUILTIN_NAMES.contains(&name) => {
                self.error(
                    ErrorCode::NotValue,
                    ident.span,
                    format!("`{name}` used as a value"),
                    "built-in names are used only in their standard forms (`JSON.stringify(x)`, `new Map()`, …)",
                    None,
                );
                None
            }
            name => {
                self.error(
                    ErrorCode::Name,
                    ident.span,
                    format!("`{name}`, which is not declared in this program"),
                    "nothing is available here except `macro`, `session`, `execution`, `module` and the standard names (Promise, JSON, Object, Array, Math, Number, String, Boolean, Date, Map, Set, Error, console)",
                    None,
                );
                None
            }
        }
    }

    /// `Math.PI`, `Number.EPSILON`, …: `Some(kind)` when the object is a built-in name.
    pub(super) fn builtin_member(
        &mut self,
        object: &Expression,
        property: &Ident,
    ) -> Option<Option<Kind>> {
        let ExpressionKind::Identifier(ident) = &strip_parens(object).kind else {
            return None;
        };

        if !self.is_builtin(&ident.name)
            || matches!(ident.name.as_str(), "undefined" | "NaN" | "Infinity")
        {
            return None;
        }

        let kind = match (ident.name.as_str(), property.name.as_str()) {
            ("Math", "PI" | "E") => Some(Kind::Num),
            ("Number", "MAX_SAFE_INTEGER" | "MIN_SAFE_INTEGER" | "EPSILON") => Some(Kind::Num),
            (object_name, member) => {
                self.unavailable(object_name, member, property);
                None
            }
        };

        Some(kind)
    }

    fn unavailable(&mut self, object: &str, member: &str, at: &Ident) {
        self.error(
            ErrorCode::NotValue,
            at.span,
            format!("`{object}.{member}`, which is not one of the available built-in forms"),
            "built-in names are used only in their standard forms",
            Some("see the list of standard names: Promise.all, JSON.stringify, Object.keys, Array.from, Math.max, …".to_string()),
        );
    }

    /// K-BUILTIN: a call of a built-in function name (`String(x)`, `parseInt(s)`).
    pub(super) fn builtin_function_call(
        &mut self,
        callee: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let (accepts, result) = match callee.name.as_str() {
            "String" => (Accepts::Printable, Kind::Data),
            "Number" => (Accepts::DataOrRaw, Kind::Num),
            "Boolean" => (Accepts::AnyValue, Kind::Data),
            "parseInt" | "parseFloat" => (Accepts::Data, Kind::Num),
            "isNaN" | "isFinite" => (Accepts::Data, Kind::Data),
            "encodeURIComponent" | "decodeURIComponent" | "encodeURI" | "decodeURI" => {
                (Accepts::Data, Kind::Data)
            }
            name => {
                self.scan_arguments(arguments);
                self.error(
                    ErrorCode::NotValue,
                    callee.span,
                    format!("`{name}(…)` called as a function"),
                    "built-in names are used only in their standard forms",
                    Some(match name {
                        "Date" => "new Date(…)".to_string(),
                        _ => "see the list of standard names".to_string(),
                    }),
                );
                return None;
            }
        };

        self.builtin_arguments(arguments, accepts, &callee.name)
            .then_some(result)
    }

    /// K-BUILTIN: `Name.method(…)` on a built-in name.
    pub(super) fn builtin_method_call(
        &mut self,
        object: &Ident,
        method: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let label = format!("{}.{}", object.name, method.name);

        match (object.name.as_str(), method.name.as_str()) {
            ("Promise", "all" | "allSettled" | "race" | "any") => {
                self.promise_combinator(&method.name, arguments, &label, method.span)
            }
            ("Promise", "resolve") => {
                let kind = self.single_argument(arguments, &label, method.span)?;
                Some(Kind::promise(kind.awaited()))
            }
            ("Promise", "reject") => {
                let kind = self.single_argument(arguments, &label, method.span)?;
                if kind.is_data_like() || kind == Kind::Unknown {
                    return Some(Kind::promise(Kind::Nil));
                }
                self.first_argument_not_data(arguments, &kind, &label);
                None
            }
            ("JSON", "stringify") => self.json_stringify(arguments, &label, method.span),
            ("JSON", "parse") => {
                if arguments.len() > 1 {
                    self.wrong_arity(arguments, 1, &label, method.span);
                    return None;
                }
                self.builtin_arguments(arguments, Accepts::Data, &label)
                    .then_some(Kind::Data)
            }
            ("Object", "keys" | "values" | "entries" | "fromEntries" | "assign" | "hasOwn") => self
                .builtin_arguments(arguments, Accepts::Data, &label)
                .then_some(Kind::Data),
            ("Array", "isArray") => self
                .builtin_arguments(arguments, Accepts::AnyValue, &label)
                .then_some(Kind::Data),
            ("Array", "from") => self.array_from(arguments, &label, method.span),
            ("Array", "of") => {
                let elements: Vec<ArrayElement> = arguments
                    .iter()
                    .map(|argument| match argument {
                        Argument::Expression(expression) => {
                            ArrayElement::Expression(expression.clone())
                        }
                        Argument::Spread { argument, span } => ArrayElement::Spread {
                            argument: argument.clone(),
                            span: *span,
                        },
                    })
                    .collect();
                let literal = Expression {
                    kind: ExpressionKind::Array(elements),
                    span: method.span,
                };
                self.value(&literal)
            }
            ("Math", name) if MATH_FUNCTIONS.contains(&name) => self
                .builtin_arguments(arguments, Accepts::Data, &label)
                .then_some(Kind::Num),
            ("Number", "isFinite" | "isInteger" | "isSafeInteger" | "isNaN") => self
                .builtin_arguments(arguments, Accepts::Data, &label)
                .then_some(Kind::Data),
            ("Number", "parseFloat" | "parseInt") | ("Date", "now" | "parse" | "UTC") => self
                .builtin_arguments(arguments, Accepts::Data, &label)
                .then_some(Kind::Num),
            ("console", "log" | "info" | "debug" | "warn" | "error") => self
                .builtin_arguments(arguments, Accepts::Printable, &label)
                .then_some(Kind::Nil),
            (object_name, member) => {
                self.scan_arguments(arguments);
                self.unavailable(object_name, member, method);
                None
            }
        }
    }

    /// `new Date(…)`, `new Map(…)`, `new Set(…)`, `new Error(…)` (G8): data.
    pub(super) fn new_builtin(&mut self, callee: &Ident, arguments: &[Argument]) -> Option<Kind> {
        let label = format!("new {}", callee.name);
        self.builtin_arguments(arguments, Accepts::Data, &label)
            .then_some(Kind::Data)
    }

    /// Checks every argument of a built-in; spreads of data are allowed.
    fn builtin_arguments(&mut self, arguments: &[Argument], accepts: Accepts, label: &str) -> bool {
        let mut ok = true;

        for argument in arguments {
            match argument {
                Argument::Expression(expression) => {
                    if let ExpressionKind::Arrow(arrow) = &strip_parens(expression).kind {
                        self.misplaced_arrow(arrow, expression.span, Some(&format!("`{label}`")));
                        ok = false;
                        continue;
                    }

                    let Some(kind) = self.argument_kind(expression, accepts) else {
                        ok = false;
                        continue;
                    };

                    if !accepted(&kind, accepts) {
                        self.not_data(
                            expression,
                            &kind,
                            &format!("`{label}`"),
                            "built-in functions take plain data; an SDK object would be converted or copied",
                        );
                        ok = false;
                    }
                }
                Argument::Spread { argument, .. } => match self.spread_elements(argument) {
                    Some(kinds) => {
                        if let Some(kind) = kinds.iter().find(|kind| !accepted(kind, accepts)) {
                            self.not_data(
                                argument,
                                &Kind::list(kind.clone()),
                                &format!("`{label}`"),
                                "built-in functions take plain data",
                            );
                            ok = false;
                        }
                    }
                    None => ok = false,
                },
            }
        }

        ok
    }

    /// An argument's kind: `Raw` only where the built-in accepts it, and a
    /// pending name left pending where any value is accepted.
    fn argument_kind(&mut self, expression: &Expression, accepts: Accepts) -> Option<Kind> {
        match accepts {
            Accepts::Data => self.value(expression),
            Accepts::DataOrRaw | Accepts::Printable | Accepts::AnyValue => self.expr(expression),
        }
    }

    /// The one argument a built-in takes, any value kind.
    fn single_argument(&mut self, arguments: &[Argument], label: &str, at: Span) -> Option<Kind> {
        match arguments {
            [] => Some(Kind::Nil),
            [Argument::Expression(expression)] => self.value(expression),
            _ => {
                self.wrong_arity(arguments, 1, label, at);
                None
            }
        }
    }

    fn first_argument_not_data(&mut self, arguments: &[Argument], kind: &Kind, label: &str) {
        if let Some(Argument::Expression(expression)) = arguments.first() {
            self.not_data(
                expression,
                kind,
                &format!("`{label}`"),
                "only plain data or a caught value is thrown",
            );
        }
    }

    /// E-ARG: not the number of arguments the form takes. Points at the
    /// first extra argument, or at the method (`at`) when one is missing.
    pub(super) fn wrong_arity(
        &mut self,
        arguments: &[Argument],
        allowed: usize,
        label: &str,
        at: Span,
    ) {
        self.scan_arguments(arguments);

        match arguments.get(allowed) {
            Some(extra) => self.error(
                ErrorCode::Arg,
                argument_span(extra),
                format!("more arguments than `{label}` takes here"),
                "built-in names are used only in their standard forms",
                None,
            ),
            None => self.error(
                ErrorCode::Arg,
                at,
                format!(
                    "`{label}` called with {} of its {allowed} arguments",
                    arguments.len()
                ),
                "built-in methods are used only in their standard forms",
                None,
            ),
        }
    }

    /// `JSON.stringify(e)` and `JSON.stringify(e, null, n)`.
    fn json_stringify(&mut self, arguments: &[Argument], label: &str, at: Span) -> Option<Kind> {
        match arguments {
            [value] => self
                .builtin_arguments(std::slice::from_ref(value), Accepts::DataOrRaw, label)
                .then_some(Kind::Data),
            [value, Argument::Expression(replacer), rest @ ..]
                if matches!(strip_parens(replacer).kind, ExpressionKind::Null)
                    && rest.len() <= 1 =>
            {
                let value_ok =
                    self.builtin_arguments(std::slice::from_ref(value), Accepts::DataOrRaw, label);
                let rest_ok = self.builtin_arguments(rest, Accepts::Data, label);
                (value_ok && rest_ok).then_some(Kind::Data)
            }
            _ => {
                self.scan_arguments(arguments);
                let span = arguments.get(1).map_or(at, argument_span);
                self.error(
                    ErrorCode::Arg,
                    span,
                    "a replacer passed to `JSON.stringify`",
                    "`JSON.stringify` takes a value, and optionally `null` and an indent",
                    Some("JSON.stringify(value, null, 2)".to_string()),
                );
                None
            }
        }
    }

    /// `Promise.all`, `allSettled`, `race`, `any`.
    fn promise_combinator(
        &mut self,
        method: &str,
        arguments: &[Argument],
        label: &str,
        at: Span,
    ) -> Option<Kind> {
        let [Argument::Expression(expression)] = arguments else {
            self.wrong_arity(arguments, 1, label, at);
            return None;
        };

        let kind = self.value(expression)?;
        let settled = |kind: Kind| -> Kind {
            let mut fields = std::collections::BTreeMap::new();
            fields.insert("value".to_string(), kind);
            fields.insert("reason".to_string(), Kind::Unknown);
            Kind::record(fields)
        };

        // The element kinds with one promise removed.
        let elements: Vec<Kind> = match &kind {
            Kind::Tuple(positions) => positions.iter().map(Kind::awaited).collect(),
            Kind::List(element) => vec![element.awaited()],
            kind if kind.is_data_like() => vec![Kind::Data],
            other => {
                self.not_data(
                    expression,
                    other,
                    &format!("`{label}`"),
                    "it takes an array of promises or values",
                );
                return None;
            }
        };

        let result = match (method, &kind) {
            ("all", Kind::Tuple(_)) => Kind::tuple(elements),
            ("allSettled", Kind::Tuple(_)) => {
                Kind::tuple(elements.into_iter().map(settled).collect())
            }
            ("all", _) => Kind::list(elements.into_iter().next().unwrap_or(Kind::Data)),
            ("allSettled", _) => {
                Kind::list(settled(elements.into_iter().next().unwrap_or(Kind::Data)))
            }
            // race, any: the join of the elements.
            _ => self.join_positions(&elements, expression.span)?,
        };

        Some(Kind::promise(result))
    }

    /// `Array.from(e)` and `Array.from(e, f)`.
    fn array_from(&mut self, arguments: &[Argument], label: &str, at: Span) -> Option<Kind> {
        match arguments {
            [Argument::Expression(source)] => match self.value(source)? {
                kind if kind.is_data_like() => Some(Kind::Data),
                Kind::List(element) => Some(Kind::List(element)),
                Kind::Tuple(positions) => {
                    Some(Kind::list(self.join_positions(&positions, source.span)?))
                }
                other => {
                    self.not_data(
                        source,
                        &other,
                        &format!("`{label}`"),
                        "it copies plain data or a list",
                    );
                    None
                }
            },
            [Argument::Expression(source), mapper] => {
                let source_ok = self.data_like(source, &format!("`{label}`"));
                let result = self.callback(
                    mapper,
                    &CallbackArgs::new(vec![Kind::Data, Kind::Num]),
                    label,
                    false,
                );
                let result = result?;
                if !source_ok {
                    return None;
                }
                Some(if result.is_data_like() {
                    Kind::Data
                } else {
                    Kind::list(result)
                })
            }
            _ => {
                self.wrong_arity(arguments, 2, label, at);
                None
            }
        }
    }
}

/// Whether a kind is accepted by a built-in's argument rule.
fn accepted(kind: &Kind, accepts: Accepts) -> bool {
    match accepts {
        Accepts::Data => kind.is_data_like(),
        Accepts::DataOrRaw => kind.is_data_like() || *kind == Kind::Raw,
        Accepts::Printable => kind.is_data_like() || matches!(kind, Kind::Raw | Kind::Unknown),
        Accepts::AnyValue => true,
    }
}
