//! K-DATACALL and K-LISTCALL: the built-in methods of plain data and of
//! lists, with their tables as data.

use super::Analyzer;
use super::call::{CallbackArgs, argument_span};
use super::expect::{Expectation, Holds};
use super::expr::strip_parens;
use super::messages::describe;
use super::method_names::METHOD_NAMES;
use super::scope::Slot;
use crate::ast::{Argument, Expression, ExpressionKind, Ident};
use crate::diagnostic::ErrorCode;
use crate::kinds::Kind;

/// What a data method does with its arguments (K-DATACALL's table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DataMethod {
    /// No callback; returns data.
    Plain,
    /// No callback; returns a number (`indexOf`, `push`, …).
    Count,
    /// `map`, `flatMap`: callback `(Data, Num, Data)`.
    Map { flat: bool },
    /// `filter`, `find`, `some`, …: callback `(Data, Num, Data)`, returns data.
    Test,
    /// `findIndex`, `findLastIndex`: callback `(Data, Num, Data)`, returns a number.
    TestIndex,
    /// `forEach`: callback `(Data, Data, Data)`, returns nothing.
    ForEach,
    /// `reduce`, `reduceRight`.
    Reduce,
    /// `sort`, `toSorted`: optional callback `(Data, Data)`.
    Sort,
    /// `replace`, `replaceAll`: second argument data or a callback of data.
    Replace,
}

/// K-DATACALL's rows, except Date's `get…`/`set…` methods (from MethodNames).
const DATA_METHODS: &[(&str, DataMethod)] = &[
    ("add", DataMethod::Plain),
    ("at", DataMethod::Plain),
    ("charAt", DataMethod::Plain),
    ("charCodeAt", DataMethod::Plain),
    ("clear", DataMethod::Plain),
    ("codePointAt", DataMethod::Plain),
    ("concat", DataMethod::Plain),
    ("delete", DataMethod::Plain),
    ("endsWith", DataMethod::Plain),
    ("entries", DataMethod::Plain),
    ("every", DataMethod::Test),
    ("exec", DataMethod::Plain),
    ("fill", DataMethod::Plain),
    ("filter", DataMethod::Test),
    ("find", DataMethod::Test),
    ("findIndex", DataMethod::TestIndex),
    ("findLast", DataMethod::Test),
    ("findLastIndex", DataMethod::TestIndex),
    ("flat", DataMethod::Plain),
    ("flatMap", DataMethod::Map { flat: true }),
    ("forEach", DataMethod::ForEach),
    ("get", DataMethod::Plain),
    ("has", DataMethod::Plain),
    ("includes", DataMethod::Plain),
    ("indexOf", DataMethod::Count),
    ("join", DataMethod::Plain),
    ("keys", DataMethod::Plain),
    ("lastIndexOf", DataMethod::Count),
    ("localeCompare", DataMethod::Plain),
    ("map", DataMethod::Map { flat: false }),
    ("match", DataMethod::Plain),
    ("matchAll", DataMethod::Plain),
    ("normalize", DataMethod::Plain),
    ("padEnd", DataMethod::Plain),
    ("padStart", DataMethod::Plain),
    ("pop", DataMethod::Plain),
    ("push", DataMethod::Count),
    ("reduce", DataMethod::Reduce),
    ("reduceRight", DataMethod::Reduce),
    ("repeat", DataMethod::Plain),
    ("replace", DataMethod::Replace),
    ("replaceAll", DataMethod::Replace),
    ("reverse", DataMethod::Plain),
    ("search", DataMethod::Plain),
    ("set", DataMethod::Plain),
    ("shift", DataMethod::Plain),
    ("slice", DataMethod::Plain),
    ("some", DataMethod::Test),
    ("sort", DataMethod::Sort),
    ("splice", DataMethod::Plain),
    ("split", DataMethod::Plain),
    ("startsWith", DataMethod::Plain),
    ("substring", DataMethod::Plain),
    ("test", DataMethod::Plain),
    ("toDateString", DataMethod::Plain),
    ("toFixed", DataMethod::Plain),
    ("toISOString", DataMethod::Plain),
    ("toJSON", DataMethod::Plain),
    ("toLocaleDateString", DataMethod::Plain),
    ("toLocaleLowerCase", DataMethod::Plain),
    ("toLocaleString", DataMethod::Plain),
    ("toLocaleTimeString", DataMethod::Plain),
    ("toLocaleUpperCase", DataMethod::Plain),
    ("toLowerCase", DataMethod::Plain),
    ("toPrecision", DataMethod::Plain),
    ("toReversed", DataMethod::Plain),
    ("toSorted", DataMethod::Sort),
    ("toSpliced", DataMethod::Plain),
    ("toString", DataMethod::Plain),
    ("toUTCString", DataMethod::Plain),
    ("toUpperCase", DataMethod::Plain),
    ("trim", DataMethod::Plain),
    ("trimEnd", DataMethod::Plain),
    ("trimStart", DataMethod::Plain),
    ("unshift", DataMethod::Count),
    ("values", DataMethod::Plain),
    ("with", DataMethod::Plain),
];

/// The row of an allowed data method, Date's `get…`/`set…` included.
pub(super) fn data_method(name: &str) -> Option<DataMethod> {
    if let Some((_, method)) = DATA_METHODS
        .iter()
        .find(|(candidate, _)| *candidate == name)
    {
        return Some(*method);
    }

    let date_accessor = (name.starts_with("get") || name.starts_with("set"))
        && name
            .chars()
            .nth(3)
            .is_some_and(|letter| letter.is_ascii_uppercase())
        && METHOD_NAMES
            .iter()
            .any(|(candidate, prototypes)| *candidate == name && *prototypes == ["Date"]);

    date_accessor.then_some(DataMethod::Plain)
}

/// What a list method does (K-LISTCALL's table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListMethod {
    Map,
    FlatMap,
    /// `filter`: a fresh list of the same kind.
    Filter,
    /// `slice`, `toReversed`: a fresh list, data arguments.
    Fresh,
    ToSorted,
    Concat,
    /// `find`, `findLast`: an element.
    Find,
    /// `at`: an element.
    At,
    /// `pop`, `shift` (mutating): an element.
    Take,
    /// `some`, `every`.
    Test,
    /// `includes`.
    Includes,
    /// `findIndex`, `findLastIndex`.
    TestIndex,
    /// `indexOf`, `lastIndexOf`.
    IndexOf,
    ForEach,
    Reduce,
    /// `push`, `unshift` (mutating).
    Push,
    /// `splice` (mutating).
    Splice,
    /// `sort` (mutating).
    Sort,
    /// `reverse` (mutating).
    Reverse,
    Entries,
    Flat,
}

impl ListMethod {
    fn of(name: &str) -> Option<ListMethod> {
        let method = match name {
            "map" => ListMethod::Map,
            "flatMap" => ListMethod::FlatMap,
            "filter" => ListMethod::Filter,
            "slice" | "toReversed" => ListMethod::Fresh,
            "toSorted" => ListMethod::ToSorted,
            "concat" => ListMethod::Concat,
            "find" | "findLast" => ListMethod::Find,
            "at" => ListMethod::At,
            "pop" | "shift" => ListMethod::Take,
            "some" | "every" => ListMethod::Test,
            "includes" => ListMethod::Includes,
            "findIndex" | "findLastIndex" => ListMethod::TestIndex,
            "indexOf" | "lastIndexOf" => ListMethod::IndexOf,
            "forEach" => ListMethod::ForEach,
            "reduce" | "reduceRight" => ListMethod::Reduce,
            "push" | "unshift" => ListMethod::Push,
            "splice" => ListMethod::Splice,
            "sort" => ListMethod::Sort,
            "reverse" => ListMethod::Reverse,
            "entries" => ListMethod::Entries,
            "flat" => ListMethod::Flat,
            _ => return None,
        };
        Some(method)
    }

    /// Whether the method changes the list (refused on a tuple).
    fn mutates(self) -> bool {
        matches!(
            self,
            ListMethod::Take
                | ListMethod::Push
                | ListMethod::Splice
                | ListMethod::Sort
                | ListMethod::Reverse
        )
    }
}

/// The element kind of what a `flatMap` callback returns.
fn flattened(kind: Kind) -> Option<Kind> {
    match kind {
        Kind::List(element) => Some(element.as_ref().clone()),
        Kind::Tuple(positions) => {
            let mut joined = Kind::Nil;
            for position in positions.iter() {
                joined = joined.join(position)?;
            }
            Some(joined)
        }
        other => Some(other),
    }
}

impl Analyzer<'_> {
    /// The first argument (a callback) and the rest; E-ARG when there is none.
    fn callback_first<'arguments>(
        &mut self,
        arguments: &'arguments [Argument],
        label: &str,
        at: crate::diagnostic::Span,
    ) -> Option<(&'arguments Argument, &'arguments [Argument])> {
        let split = arguments.split_first();

        if split.is_none() {
            self.error(
                ErrorCode::Arg,
                at,
                format!("`{label}` without a callback"),
                "this method takes a callback",
                Some(format!("{label}((item) => …)")),
            );
        }

        split
    }

    /// K-DATACALL: `e.m(args)` with `e` data-like.
    pub(super) fn data_call(
        &mut self,
        object: &Expression,
        property: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let name = property.name.as_str();
        let Some(method) = data_method(name) else {
            self.scan_arguments(arguments);
            let text = self.text(object.span);
            let classes = self.table.classes_with_method(name);
            if classes.is_empty() {
                self.error(
                    ErrorCode::NoDataMethod,
                    property.span,
                    format!("`{name}` called on plain data"),
                    "it is not one of the built-in string, array, Map, Set or Date methods",
                    Some(format!("use a built-in method (`slice`, `find`, `includes`, …) or an index: `{text}[0]`")),
                );
            } else {
                // An SDK method on a value that stopped being an SDK object
                // on its way here: say so, rather than suggest an index.
                let owners = classes
                    .iter()
                    .take(3)
                    .map(|class| {
                        let article = if class.starts_with(['A', 'E', 'I', 'O', 'U']) {
                            "an"
                        } else {
                            "a"
                        };
                        format!("{article} {class}")
                    })
                    .collect::<Vec<_>>()
                    .join(" or ");
                self.error(
                    ErrorCode::NoDataMethod,
                    property.span,
                    format!("`{name}`, a method of {owners}, called on `{text}`, which is plain data here"),
                    "an SDK object stays one in a variable, a list or an object field; a value read from a `Map`, a `Record`, `JSON.parse`, a result's `data` or an untyped (`any`) parameter is plain data",
                    Some(format!("call `{name}` on the SDK object itself: keep it in a list and find it there (`list.find((item) => item.id === id)`), or get it again with the namespace's `byId`")),
                );
            }
            return None;
        };

        let label = format!(".{name}");
        let element = || CallbackArgs::new(vec![Kind::Data, Kind::Num, Kind::Data]);

        match method {
            DataMethod::Plain => self.data_arguments(arguments, &label).then_some(Kind::Data),
            DataMethod::Count if matches!(name, "push" | "unshift") => {
                let target = self.text(object.span);
                let holds = self.holds_of(object);
                let mut ok = true;
                for argument in arguments {
                    let expression = match argument {
                        Argument::Expression(expression)
                        | Argument::Spread {
                            argument: expression,
                            ..
                        } => expression,
                    };
                    ok &= self.expect(
                        expression,
                        &Kind::Data,
                        &Expectation::Stored {
                            target: target.clone(),
                            holds: holds.clone(),
                        },
                    );
                }
                ok.then_some(Kind::Num)
            }
            DataMethod::Count => self.data_arguments(arguments, &label).then_some(Kind::Num),
            DataMethod::Map { flat } => {
                let (first, rest) = self.callback_first(arguments, &label, property.span)?;
                let result = self.callback(first, &element(), &label, !flat);
                let rest_ok = self.data_arguments(rest, &label);
                let result = result?;
                let result = if flat {
                    self.flat_result(result, property)?
                } else {
                    result
                };
                if !rest_ok {
                    return None;
                }
                Some(if result.is_data_like() {
                    Kind::Data
                } else {
                    Kind::list(result)
                })
            }
            DataMethod::Test | DataMethod::TestIndex => {
                let (first, rest) = self.callback_first(arguments, &label, property.span)?;
                let conversions = name == "filter";
                let result = self.callback(first, &element(), &label, conversions);
                let rest_ok = self.data_arguments(rest, &label);
                result?;
                rest_ok.then_some(if method == DataMethod::Test {
                    Kind::Data
                } else {
                    Kind::Num
                })
            }
            DataMethod::ForEach => {
                let (first, rest) = self.callback_first(arguments, &label, property.span)?;
                let result = self.callback(
                    first,
                    &CallbackArgs::new(vec![Kind::Data, Kind::Data, Kind::Data]),
                    &label,
                    false,
                );
                let rest_ok = self.data_arguments(rest, &label);
                result?;
                rest_ok.then_some(Kind::Nil)
            }
            DataMethod::Reduce => self.reduce(arguments, None, &label, property.span),
            DataMethod::Sort => match arguments {
                [] => Some(Kind::Data),
                [compare] => {
                    self.callback(
                        compare,
                        &CallbackArgs::new(vec![Kind::Data, Kind::Data]),
                        &label,
                        false,
                    )?;
                    Some(Kind::Data)
                }
                _ => {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    None
                }
            },
            DataMethod::Replace => self.replace(arguments, &label),
        }
    }

    /// Arguments of a data method without callbacks: data-like (spreads of data too).
    fn data_arguments(&mut self, arguments: &[Argument], label: &str) -> bool {
        let mut ok = true;

        for argument in arguments {
            match argument {
                Argument::Expression(expression) => {
                    if let ExpressionKind::Arrow(arrow) = &strip_parens(expression).kind {
                        self.misplaced_arrow(arrow, expression.span, Some(&format!("`{label}`")));
                        ok = false;
                        continue;
                    }
                    ok &= self.data_like(expression, &format!("an argument of `{label}`"));
                }
                Argument::Spread { argument, .. } => match self.spread_elements(argument) {
                    Some(kinds) if kinds.iter().all(Kind::is_data_like) => {}
                    Some(_) => {
                        self.error(
                            ErrorCode::NotData,
                            argument.span,
                            format!("`...` of SDK objects into `{label}`"),
                            "built-in methods of data take plain data",
                            None,
                        );
                        ok = false;
                    }
                    None => ok = false,
                },
            }
        }

        ok
    }

    /// `replace`/`replaceAll`: a data pattern, then data or a callback of data.
    fn replace(&mut self, arguments: &[Argument], label: &str) -> Option<Kind> {
        let [pattern, replacement] = arguments else {
            return self.data_arguments(arguments, label).then_some(Kind::Data);
        };

        let pattern_ok = self.data_arguments(std::slice::from_ref(pattern), label);

        let is_callback = match replacement {
            Argument::Expression(expression) => match &strip_parens(expression).kind {
                ExpressionKind::Arrow(_) => true,
                ExpressionKind::Identifier(ident) => self
                    .scopes
                    .resolve(&ident.name)
                    .and_then(|id| self.scopes.get(id))
                    .is_some_and(|binding| matches!(binding.slot, Slot::Function(_))),
                _ => false,
            },
            Argument::Spread { .. } => false,
        };

        let replacement_ok = if is_callback {
            let args = CallbackArgs {
                supplied: vec![Kind::Data],
                rest: Kind::Data,
            };
            match self.callback(replacement, &args, label, false) {
                Some(result) if result.is_data_like() || result == Kind::Raw => true,
                Some(result) => {
                    let span = argument_span(replacement);
                    self.error(
                        ErrorCode::NotData,
                        span,
                        format!("a `{label}` callback that returns {}", describe(&result)),
                        "the replacement is turned into text",
                        Some("return plain data".to_string()),
                    );
                    false
                }
                None => false,
            }
        } else {
            self.data_arguments(std::slice::from_ref(replacement), label)
        };

        (pattern_ok && replacement_ok).then_some(Kind::Data)
    }

    /// `reduce`/`reduceRight` on data (`list` is `None`) or on a list.
    fn reduce(
        &mut self,
        arguments: &[Argument],
        list: Option<(&Kind, &Kind)>,
        label: &str,
        at: crate::diagnostic::Span,
    ) -> Option<Kind> {
        let (reducer, initial) = match arguments {
            [reducer] if list.is_none() => (reducer, None),
            [reducer, initial] => (reducer, Some(initial)),
            _ => {
                self.scan_arguments(arguments);
                let span = arguments.first().map_or(at, argument_span);
                self.error(
                    ErrorCode::Arg,
                    span,
                    format!("`{label}` without an initial value"),
                    "the checker needs the initial value to know what the reduction carries",
                    Some(format!("{label}((total, item) => …, initialValue)")),
                );
                return None;
            }
        };

        // κ: the kind of the initial value (`Data` when it is data-like or absent).
        let carried = match initial {
            Some(Argument::Expression(expression)) => match self.value(expression)? {
                // K-LISTCALL keeps κₐ, so a numeric start counts (`Num`);
                // K-DATACALL's row reads any data-like start as `Data`.
                Kind::Num if list.is_some() => Kind::Num,
                kind if kind.is_data_like() => Kind::Data,
                kind @ (Kind::Obj(_)
                | Kind::List(_)
                | Kind::Tuple(_)
                | Kind::Record(_)
                | Kind::Promise(_)) => kind,
                other => {
                    self.not_data(
                        expression,
                        &other,
                        &format!("`{label}`"),
                        "the initial value is plain data, SDK objects or lists",
                    );
                    return None;
                }
            },
            Some(Argument::Spread { argument, span }) => {
                self.expr(argument);
                self.error(
                    ErrorCode::Arg,
                    *span,
                    format!("`...` as the initial value of `{label}`"),
                    "the checker needs the initial value itself to know what the reduction carries",
                    Some(format!("{label}((total, item) => …, initialValue)")),
                );
                return None;
            }
            None => Kind::Data,
        };

        let supplied = match list {
            Some((element, whole)) => {
                vec![carried.clone(), element.clone(), Kind::Num, whole.clone()]
            }
            None => vec![carried.clone(), Kind::Data, Kind::Num, Kind::Data],
        };

        let result = self.callback(reducer, &CallbackArgs::new(supplied), label, false)?;

        if !result.fits(&carried) {
            let expression = match reducer {
                Argument::Expression(expression)
                | Argument::Spread {
                    argument: expression,
                    ..
                } => expression,
            };
            self.misfit(
                expression,
                &result,
                &carried,
                &Expectation::CallbackResult {
                    method: label.to_string(),
                },
            );
            return None;
        }

        Some(carried)
    }

    fn flat_result(&mut self, result: Kind, property: &Ident) -> Option<Kind> {
        match flattened(result) {
            Some(kind) => Some(kind),
            None => {
                self.error(
                    ErrorCode::Mixed,
                    property.span,
                    "a `flatMap` callback returning an array of mixed kinds",
                    "an array holds SDK objects or plain data, not both",
                    None,
                );
                None
            }
        }
    }

    /// Where the kind of the binding an expression names came from.
    pub(super) fn holds_of(&self, expression: &Expression) -> Holds {
        if let ExpressionKind::Identifier(ident) = &strip_parens(expression).kind
            && let Some(binding) = self
                .scopes
                .resolve(&ident.name)
                .and_then(|id| self.scopes.get(id))
        {
            return match &binding.slot {
                Slot::Value {
                    decided: Some(decision),
                    ..
                } => Holds::Decided(decision.clone()),
                _ => Holds::Declared(binding.declared),
            };
        }

        Holds::Declared(expression.span)
    }

    /// K-LISTCALL: `e.m(args)` with `e : List(κ)` or a tuple.
    pub(super) fn list_call(
        &mut self,
        object: &Expression,
        list: &Kind,
        property: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let name = property.name.as_str();
        let label = format!(".{name}");
        let is_tuple = matches!(list, Kind::Tuple(_));

        let method = ListMethod::of(name).filter(|method| !(is_tuple && method.mutates()));
        let Some(method) = method else {
            self.scan_arguments(arguments);
            let text = self.text(object.span);
            let why = match name {
                "join" | "toString" | "toLocaleString" => "it would turn SDK objects into text".to_string(),
                _ if is_tuple && ListMethod::of(name).is_some() => {
                    "an array literal of mixed kinds cannot be changed".to_string()
                }
                _ => "an array of SDK objects has `length`, an index and the list methods (`map`, `filter`, `find`, `push`, …)".to_string(),
            };
            self.error(
                ErrorCode::NoMember,
                property.span,
                format!("`{name}` called on {}", describe(list)),
                why,
                Some(format!(
                    "map it to data first: `{text}.map((item) => item.id).{name}(…)`"
                )),
            );
            return None;
        };

        // A tuple is read as a list of the join of its positions.
        let element = match list {
            Kind::List(element) => element.as_ref().clone(),
            Kind::Tuple(positions) => self.join_positions(positions, object.span)?,
            _ => return None,
        };
        let fresh = Kind::list(element.clone());
        let per_element = || CallbackArgs::new(vec![element.clone(), Kind::Num, list.clone()]);

        match method {
            ListMethod::Map | ListMethod::FlatMap => {
                let [mapper] = arguments else {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    return None;
                };
                let result = self.callback(mapper, &per_element(), &label, false)?;
                let result = if method == ListMethod::FlatMap {
                    self.flat_result(result, property)?
                } else {
                    result
                };
                Some(if result.is_data_like() {
                    Kind::Data
                } else {
                    Kind::list(result)
                })
            }
            ListMethod::Filter => {
                let [predicate] = arguments else {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    return None;
                };
                // `filter(Boolean)` is allowed on any list.
                let boolean = matches!(
                    predicate,
                    Argument::Expression(Expression { kind: ExpressionKind::Identifier(ident), .. })
                        if ident.name == "Boolean" && self.is_builtin("Boolean")
                );
                if !boolean {
                    self.callback(predicate, &per_element(), &label, false)?;
                }
                Some(fresh)
            }
            ListMethod::Fresh => self.data_arguments(arguments, &label).then_some(fresh),
            ListMethod::ToSorted | ListMethod::Sort => {
                // A comparator is required: the default order converts every
                // element to text, which calls into SDK objects.
                match arguments {
                    [] => {
                        let text = self.text(object.span);
                        self.error(
                            ErrorCode::Arg,
                            property.span,
                            format!("`{label}` without a comparator on {}", describe(list)),
                            "the default order turns each element into text, which calls into SDK objects",
                            Some(format!("{text}{label}((a, b) => …)")),
                        );
                        return None;
                    }
                    [compare] => {
                        self.callback(
                            compare,
                            &CallbackArgs::new(vec![element.clone(), element.clone()]),
                            &label,
                            false,
                        )?;
                    }
                    _ => {
                        self.wrong_arity(arguments, 1, &label, property.span);
                        return None;
                    }
                }
                Some(if method == ListMethod::Sort {
                    list.clone()
                } else {
                    fresh
                })
            }
            ListMethod::Concat => {
                let mut ok = true;
                for argument in arguments {
                    let expression = match argument {
                        Argument::Expression(expression)
                        | Argument::Spread {
                            argument: expression,
                            ..
                        } => expression,
                    };
                    let Some(kind) = self.value(expression) else {
                        ok = false;
                        continue;
                    };
                    // The result is a new array, so arguments are read, never shared.
                    let fits = match &kind {
                        Kind::List(other) => other.fits(&element),
                        Kind::Tuple(positions) => {
                            positions.iter().all(|position| position.fits(&element))
                        }
                        Kind::Empty | Kind::Nil => true,
                        other => other.fits(&element),
                    };
                    if !fits {
                        self.misfit(
                            expression,
                            &kind,
                            &fresh,
                            &Expectation::Stored {
                                target: self.text(object.span),
                                holds: self.holds_of(object),
                            },
                        );
                        ok = false;
                    }
                }
                ok.then_some(fresh)
            }
            ListMethod::Find => {
                let [predicate] = arguments else {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    return None;
                };
                self.callback(predicate, &per_element(), &label, false)?;
                Some(element)
            }
            ListMethod::At => self.data_arguments(arguments, &label).then_some(element),
            ListMethod::Take => {
                if !arguments.is_empty() {
                    self.wrong_arity(arguments, 0, &label, property.span);
                    return None;
                }
                Some(element)
            }
            ListMethod::Test | ListMethod::TestIndex | ListMethod::ForEach => {
                let [predicate] = arguments else {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    return None;
                };
                self.callback(predicate, &per_element(), &label, false)?;
                Some(match method {
                    ListMethod::Test => Kind::Data,
                    ListMethod::TestIndex => Kind::Num,
                    _ => Kind::Nil,
                })
            }
            ListMethod::Includes | ListMethod::IndexOf => {
                // Exactly one value, compared by identity; a start position
                // would be converted to a number.
                let [Argument::Expression(expression)] = arguments else {
                    self.wrong_arity(arguments, 1, &label, property.span);
                    return None;
                };
                self.value(expression)?;
                Some(if method == ListMethod::Includes {
                    Kind::Data
                } else {
                    Kind::Num
                })
            }
            ListMethod::Reduce => {
                self.reduce(arguments, Some((&element, list)), &label, property.span)
            }
            ListMethod::Push => {
                let target = self.text(object.span);
                let holds = self.holds_of(object);
                let mut ok = true;
                for argument in arguments {
                    match argument {
                        Argument::Expression(expression) => {
                            ok &= self.expect(
                                expression,
                                &element,
                                &Expectation::Stored {
                                    target: target.clone(),
                                    holds: holds.clone(),
                                },
                            );
                        }
                        Argument::Spread { argument, .. } => {
                            let Some(kinds) = self.spread_elements(argument) else {
                                ok = false;
                                continue;
                            };
                            if let Some(kind) = kinds.iter().find(|kind| !kind.fits(&element)) {
                                self.misfit(
                                    argument,
                                    kind,
                                    &element,
                                    &Expectation::Stored {
                                        target: target.clone(),
                                        holds: holds.clone(),
                                    },
                                );
                                ok = false;
                            }
                        }
                    }
                }
                ok.then_some(Kind::Num)
            }
            ListMethod::Splice => {
                let target = self.text(object.span);
                let holds = self.holds_of(object);
                let mut ok = true;
                for (position, argument) in arguments.iter().enumerate() {
                    let Argument::Expression(expression) = argument else {
                        self.scan_arguments(std::slice::from_ref(argument));
                        ok = false;
                        continue;
                    };
                    ok &= if position < 2 {
                        self.data_like(expression, "a position of `.splice`")
                    } else {
                        self.expect(
                            expression,
                            &element,
                            &Expectation::Stored {
                                target: target.clone(),
                                holds: holds.clone(),
                            },
                        )
                    };
                }
                ok.then_some(fresh)
            }
            ListMethod::Reverse => {
                if !arguments.is_empty() {
                    self.wrong_arity(arguments, 0, &label, property.span);
                    return None;
                }
                Some(list.clone())
            }
            ListMethod::Entries => {
                if !arguments.is_empty() {
                    self.wrong_arity(arguments, 0, &label, property.span);
                    return None;
                }
                Some(Kind::list(Kind::tuple(vec![Kind::Num, element])))
            }
            ListMethod::Flat => match element {
                Kind::List(inner) if arguments.is_empty() => Some(Kind::List(inner)),
                _ => {
                    self.scan_arguments(arguments);
                    self.error(
                        ErrorCode::NoMember,
                        property.span,
                        format!("`flat` called on {}", describe(list)),
                        "`flat()` flattens a list of lists",
                        Some("use `flatMap` to build one list".to_string()),
                    );
                    None
                }
            },
        }
    }
}
