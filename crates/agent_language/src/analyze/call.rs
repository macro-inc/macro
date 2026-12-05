//! Calls: the callee forms (E-CALLEE), K-SDKCALL, K-MODULE, K-CALL, K-THEN
//! and K-CALLBACK. Data and list methods are in `methods.rs`, built-ins in
//! `builtins.rs`.

use std::collections::BTreeSet;

use super::Analyzer;
use super::expect::{Expectation, ordinal};
use super::expr::strip_parens;
use super::function::ParamSource;
use super::messages::describe;
use super::report::Resolved;
use super::scope::{FnId, Slot};
use crate::ast::{Argument, ArrowFunction, Expression, ExpressionKind, Ident};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::{Kind, Receiver};
use crate::table::Member;

/// The kinds a built-in passes to a callback (K-CALLBACK).
pub(super) struct CallbackArgs {
    /// One kind per argument passed.
    pub supplied: Vec<Kind>,
    /// The kind of parameters beyond those passed (`Nil`; `Data` for `replace`).
    pub rest: Kind,
}

impl CallbackArgs {
    pub fn new(supplied: Vec<Kind>) -> Self {
        CallbackArgs {
            supplied,
            rest: Kind::Nil,
        }
    }
}

impl Analyzer<'_> {
    /// A call expression: dispatches on the callee's form.
    pub(super) fn call(
        &mut self,
        whole: &Expression,
        callee: &Expression,
        arguments: &[Argument],
    ) -> Option<Kind> {
        match &callee.kind {
            ExpressionKind::Member {
                object, property, ..
            } => self.method_call(whole, object, property, arguments),
            ExpressionKind::Identifier(ident) => self.name_call(ident, arguments),
            _ => {
                // E-CALLEE: a parenthesized expression, an index, the result of a
                // call, … Its parts are still analyzed so their keys are collected
                // (a function name in parentheses is not a value to analyze).
                let names_a_function = match &strip_parens(callee).kind {
                    ExpressionKind::Identifier(ident) => self
                        .scopes
                        .resolve(&ident.name)
                        .and_then(|id| self.scopes.get(id))
                        .is_some_and(|binding| matches!(binding.slot, Slot::Function(_))),
                    _ => false,
                };
                if !names_a_function {
                    self.expr(callee);
                }
                self.scan_arguments(arguments);
                self.error(
                    ErrorCode::Callee,
                    callee.span,
                    format!("`{}` called", self.text(callee.span)),
                    "only a function name or `object.method` can be called, so the checker knows what runs",
                    Some("call a function by its name".to_string()),
                );
                None
            }
        }
    }

    /// Analyzes arguments whose call was refused, for their keys and errors.
    pub(super) fn scan_arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            let expression = match argument {
                Argument::Expression(expression) => expression,
                Argument::Spread { argument, .. } => argument,
            };

            match &strip_parens(expression).kind {
                ExpressionKind::Arrow(arrow) => self.misplaced_arrow(arrow, expression.span, None),
                _ => {
                    self.expr(expression);
                }
            }
        }
    }

    /// `f(args)`: a user function (K-CALL) or a built-in function (K-BUILTIN).
    fn name_call(&mut self, callee: &Ident, arguments: &[Argument]) -> Option<Kind> {
        let Some(id) = self.scopes.resolve(&callee.name) else {
            return self.builtin_function_call(callee, arguments);
        };

        let slot = self.scopes.get(id).map(|binding| binding.slot.clone());

        match slot {
            Some(Slot::Function(_)) if callee.name == "main" => {
                self.scan_arguments(arguments);
                self.error(
                    ErrorCode::Context,
                    callee.span,
                    "a call of `main`",
                    "the host calls `main` once, with `macro`, `session`, `execution` and `module`; the program never does",
                    Some("move the shared steps into a helper function and call that".to_string()),
                );
                None
            }
            Some(Slot::Function(function)) => self.user_call(function, callee, arguments),
            Some(Slot::Poisoned) | None => {
                self.scan_arguments(arguments);
                None
            }
            Some(_) => {
                self.scan_arguments(arguments);
                self.error(
                    ErrorCode::Callee,
                    callee.span,
                    format!("`{}` called, but it holds a value, not a function", callee.name),
                    "only functions declared in the program, SDK methods and built-ins can be called",
                    Some("call a function by its name".to_string()),
                );
                None
            }
        }
    }

    /// `e.m(args)`.
    fn method_call(
        &mut self,
        whole: &Expression,
        object: &Expression,
        property: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        if let ExpressionKind::Identifier(ident) = &strip_parens(object).kind {
            if let Some(id) = self.scopes.resolve(&ident.name)
                && matches!(
                    self.scopes.get(id).map(|binding| &binding.slot),
                    Some(Slot::Module)
                )
            {
                return self.module_call(property, arguments);
            }

            if self.is_builtin(&ident.name)
                && !matches!(ident.name.as_str(), "undefined" | "NaN" | "Infinity")
            {
                return self.builtin_method_call(ident, property, arguments);
            }
        }

        // K-PENDING: `x.push(e…)` fixes an empty start to the list of the arguments.
        if property.name == "push"
            && let Some((id, Kind::Empty)) = self.pending_binding(object)
        {
            return self.push_into_pending(id, object, arguments);
        }

        let Some(object_kind) = self.value(object) else {
            self.scan_arguments(arguments);
            return None;
        };

        match object_kind {
            Kind::Obj(receivers) => self.sdk_call(whole, object, &receivers, property, arguments),
            kind if kind.is_data_like() => self.data_call(object, property, arguments),
            Kind::List(_) | Kind::Tuple(_) => {
                self.list_call(object, &object_kind, property, arguments)
            }
            Kind::Promise(inner)
                if matches!(property.name.as_str(), "then" | "catch" | "finally") =>
            {
                self.then_call(&inner, property, arguments)
            }
            Kind::Unknown => {
                self.scan_arguments(arguments);
                let text = self.text(object.span);
                let readable = self.unknown_fields();
                self.error(
                    ErrorCode::Unknown,
                    property.span,
                    format!("`.{}(…)` called on a caught value", property.name),
                    format!("what was thrown is not known; only {readable} can be read"),
                    Some(format!(
                        "{text} instanceof Error ? {text}.message : String({text})"
                    )),
                );
                None
            }
            Kind::Record(_) => {
                self.scan_arguments(arguments);
                let text = self.text(object.span);
                self.error(
                    ErrorCode::NoMember,
                    property.span,
                    format!(
                        "`{}` called on an object holding SDK objects",
                        property.name
                    ),
                    "such an object has fields, not methods",
                    Some(format!(
                        "call methods on its fields: `{text}.field.method(…)`"
                    )),
                );
                None
            }
            other => {
                self.scan_arguments(arguments);
                self.no_member_on(object.span, &other, property);
                None
            }
        }
    }

    /// `x.push(e…)` on a pending empty array (K-PENDING).
    fn push_into_pending(
        &mut self,
        id: usize,
        object: &Expression,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let mut joined = Kind::Nil;
        let mut ok = true;

        for argument in arguments {
            let kinds = match argument {
                Argument::Expression(expression) => {
                    self.element(expression, "an array").map(|kind| vec![kind])
                }
                Argument::Spread { argument, .. } => self.spread_elements(argument),
            };

            let Some(kinds) = kinds else {
                ok = false;
                continue;
            };

            for kind in kinds {
                match joined.join(&kind) {
                    Some(join) => joined = join,
                    None => {
                        let span = argument_span(argument);
                        self.error(
                            ErrorCode::Mixed,
                            span,
                            format!(
                                "{} and {} pushed together",
                                describe(&joined),
                                describe(&kind)
                            ),
                            "an array holds SDK objects or plain data, not both",
                            None,
                        );
                        ok = false;
                    }
                }
            }
        }

        if !ok {
            return None;
        }

        let pushed = arguments
            .iter()
            .map(|argument| self.text(argument_span(argument)))
            .collect::<Vec<_>>()
            .join(", ");
        let kind = if joined.is_data_like() {
            Kind::Data
        } else {
            Kind::list(joined)
        };
        self.fix_pending(
            id,
            kind,
            object.span,
            format!("where `{pushed}` was pushed"),
        );
        Some(Kind::Num)
    }

    /// K-SDKCALL.
    fn sdk_call(
        &mut self,
        whole: &Expression,
        object: &Expression,
        receivers: &BTreeSet<Receiver>,
        property: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let name = property.name.as_str();
        let lookups: Vec<(&str, Member)> = receivers
            .iter()
            .map(|receiver| (receiver.as_ref(), self.table.lookup(receiver, name)))
            .collect();

        // The keys first: an error below never drops one (A49).
        let mut keys: Vec<String> = Vec::new();
        let mut found_call = false;
        for (receiver, lookup) in &lookups {
            if let Member::Call(call) = lookup {
                found_call = true;
                let resolved = Resolved {
                    receiver,
                    member: name,
                    request: call.request,
                    hint: call.hint,
                    declared_in: call.declared_in.as_deref(),
                };
                keys.extend(self.report.member(&resolved, property.span));
            }
        }
        let label = keys.join("` and `");
        self.last_sdk_call = Some((whole.span, label.clone()));

        if let Some((receiver, _)) = lookups.iter().find(|(_, lookup)| *lookup == Member::Hidden) {
            self.scan_arguments(arguments);
            self.hidden(receiver, property);
            return None;
        }

        if let Some((receiver, _)) = lookups
            .iter()
            .find(|(_, lookup)| matches!(lookup, Member::Prop(_)))
        {
            self.scan_arguments(arguments);
            let text = self.text(object.span);
            self.error(
                ErrorCode::NotCallable,
                property.span,
                format!("`{receiver}.{name}` called, but it is a property"),
                "a property is read, not called",
                Some(format!("{text}.{name}")),
            );
            return None;
        }

        if !found_call {
            self.scan_arguments(arguments);
            let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
            self.no_sdk_member(&names, property, true);
            return None;
        }

        let arguments_ok = self.sdk_arguments(arguments, &label);

        let mut joined: Option<Kind> = None;
        for (_, lookup) in &lookups {
            if let Member::Call(call) = lookup {
                joined = match joined {
                    None => Some(call.returns.clone()),
                    Some(previous) => match previous.join(&call.returns) {
                        Some(join) => Some(join),
                        None => {
                            self.error(
                                ErrorCode::Mixed,
                                property.span,
                                format!(
                                    "`{name}` returns {} on one class and {} on another",
                                    describe(&previous),
                                    describe(&call.returns)
                                ),
                                "a value is an SDK object or plain data, never either",
                                Some("call it on one class at a time".to_string()),
                            );
                            return None;
                        }
                    },
                };
            }
        }

        if !arguments_ok {
            return None;
        }

        joined
    }

    /// K-SDKCALL's arguments: data-like, `Obj`, `List`, `Tuple`, `Record` or
    /// `Opaque`; a spread of data or a list.
    fn sdk_arguments(&mut self, arguments: &[Argument], label: &str) -> bool {
        let mut ok = true;

        for argument in arguments {
            match argument {
                Argument::Expression(expression) => {
                    if self.function_argument(expression, label) {
                        ok = false;
                        continue;
                    }

                    let Some(kind) = self.expr(expression) else {
                        ok = false;
                        continue;
                    };

                    let accepted = kind.is_data_like()
                        || matches!(
                            kind,
                            Kind::Obj(_)
                                | Kind::List(_)
                                | Kind::Tuple(_)
                                | Kind::Record(_)
                                | Kind::Opaque
                        );

                    if !accepted {
                        let text = self.text(expression.span);
                        let write = match kind {
                            Kind::Promise(_) => {
                                let method = label.rsplit('.').next().unwrap_or(label);
                                format!("await it first: `.{method}(await {text})`")
                            }
                            Kind::Stream(_) => {
                                format!("collect it first with `for await (const item of {text})`")
                            }
                            Kind::Unknown => format!("pass `String({text})`"),
                            Kind::Raw => format!("pass `String({text})`"),
                            _ => "pass plain data or SDK objects".to_string(),
                        };
                        self.error(
                            ErrorCode::SdkArg,
                            expression.span,
                            format!("{} passed to `{label}`", describe(&kind)),
                            "SDK methods take data and SDK objects",
                            Some(write),
                        );
                        ok = false;
                    }
                }
                Argument::Spread { argument, .. } => match self.value(argument) {
                    Some(kind)
                        if kind.is_data_like()
                            || matches!(kind, Kind::List(_) | Kind::Tuple(_)) => {}
                    Some(kind) => {
                        self.spread_error(argument, &kind);
                        ok = false;
                    }
                    None => ok = false,
                },
            }
        }

        ok
    }

    /// K-NOFN: a function given as an argument to anything but a built-in
    /// callback position is E-FN. Returns whether the argument was one.
    fn function_argument(&mut self, expression: &Expression, label: &str) -> bool {
        match &strip_parens(expression).kind {
            ExpressionKind::Arrow(arrow) => {
                self.misplaced_arrow(arrow, expression.span, Some(&format!("`{label}`")));
                true
            }
            ExpressionKind::Identifier(ident) => {
                let is_function = self
                    .scopes
                    .resolve(&ident.name)
                    .and_then(|id| self.scopes.get(id))
                    .is_some_and(|binding| matches!(binding.slot, Slot::Function(_)));

                if is_function {
                    self.function_value_error(expression.span, Some(&format!("`{label}`")));
                }
                is_function
            }
            _ => false,
        }
    }

    /// E-FN: a function stored or passed on.
    pub(super) fn function_value_error(&mut self, span: Span, passed_to: Option<&str>) {
        let found = match passed_to {
            Some(target) if target.starts_with('`') => format!("a function passed to {target}"),
            Some(place) => format!("a function in {place}"),
            None => "a function used as a value".to_string(),
        };
        self.error(
            ErrorCode::Fn,
            span,
            found,
            "functions can be called by name or given to built-in methods (`map`, `filter`, `then`, …), not stored or passed on",
            Some("write the steps where they happen, or call the function by name there".to_string()),
        );
    }

    /// K-MODULE.
    fn module_call(&mut self, function: &Ident, arguments: &[Argument]) -> Option<Kind> {
        let name = function.name.as_str();
        self.report.module_function(name);

        if name == "then" {
            self.scan_arguments(arguments);
            self.error(
                ErrorCode::NoMember,
                function.span,
                "`module.then`",
                "the module is not a promise; only its exported functions are called",
                Some("await module.render(data)".to_string()),
            );
            return None;
        }

        let label = format!("module.{name}");
        let mut ok = true;

        for argument in arguments {
            let (expression, spread) = match argument {
                Argument::Expression(expression) => (expression, false),
                Argument::Spread { argument, .. } => (argument, true),
            };

            if self.function_argument(expression, &label) {
                ok = false;
                continue;
            }

            let Some(kind) = self.value(expression) else {
                ok = false;
                continue;
            };

            if !kind.is_data_like() {
                let text = self.text(expression.span);
                let found = if spread {
                    format!("`...` of {} passed to `{label}`", describe(&kind))
                } else {
                    format!("{} passed to `{label}`", describe(&kind))
                };
                self.error(
                    ErrorCode::ModuleArg,
                    expression.span,
                    found,
                    "the module has no Macro access; only plain data crosses",
                    Some(match kind {
                        Kind::Promise(_) => format!("await it first: `await module.{name}(await {text})`"),
                        _ => format!("read what it needs first: `await module.{name}({{ name: await {text}.name() }})`"),
                    }),
                );
                ok = false;
            }
        }

        ok.then(|| Kind::promise(Kind::Data))
    }

    /// K-CALL: a call of a function declared in the program.
    fn user_call(
        &mut self,
        function: FnId,
        callee: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let params = self.functions.get(function)?.params.clone();
        let mut ok = true;

        for (position, argument) in arguments.iter().enumerate() {
            let expression = match argument {
                Argument::Expression(expression) => expression,
                Argument::Spread { argument, span } => {
                    self.expr(argument);
                    self.error(
                        ErrorCode::Arg,
                        *span,
                        format!("`...` in a call to `{}`", callee.name),
                        "each parameter receives exactly the argument at its position",
                        Some("pass each argument by position".to_string()),
                    );
                    ok = false;
                    continue;
                }
            };

            if self.function_argument(expression, &callee.name) {
                ok = false;
                continue;
            }

            let Some(param) = params.get(position) else {
                self.expr(expression);
                self.error(
                    ErrorCode::Arg,
                    expression.span,
                    format!(
                        "a {} argument to `{}`, which has {} parameters",
                        ordinal(position),
                        callee.name,
                        params.len()
                    ),
                    "each argument goes to the parameter at its position",
                    Some(format!("pass at most {} arguments", params.len())),
                );
                ok = false;
                continue;
            };

            let expectation = Expectation::Argument {
                function: callee.name.clone(),
                parameter: param.name.clone(),
                position,
                declared: param.span,
                annotated: param.annotated,
            };
            ok &= self.expect(expression, &param.kind, &expectation);
        }

        let result = self.function_result(function);
        if ok { result } else { None }
    }

    /// The result kind of a call to a function: its analyzed result, or for a
    /// call before its body is analyzed its declared result type, or `Data`
    /// (`Promise(Data)` if async), checked later (K-FN-FWD).
    pub(super) fn function_result(&mut self, function: FnId) -> Option<Kind> {
        let info = self.functions.get_mut(function)?;

        if let Some(result) = &info.result {
            return Some(result.clone());
        }

        if let Some(declared) = &info.declared_result {
            return Some(declared.clone());
        }

        info.forward_assumed = true;
        Some(if info.is_async {
            Kind::promise(Kind::Data)
        } else {
            Kind::Data
        })
    }

    /// K-CALLBACK: a callback given to a built-in, which passes it the kinds
    /// in `args`. Returns the callback's result kind.
    pub(super) fn callback(
        &mut self,
        argument: &Argument,
        args: &CallbackArgs,
        method: &str,
        conversions: bool,
    ) -> Option<Kind> {
        let expression = match argument {
            Argument::Expression(expression) => expression,
            Argument::Spread { argument, span } => {
                self.expr(argument);
                self.error(
                    ErrorCode::Arg,
                    *span,
                    format!("`...` where `{method}` takes a callback"),
                    "a callback is an arrow function or a function name",
                    None,
                );
                return None;
            }
        };

        let inner = strip_parens(expression);

        match &inner.kind {
            ExpressionKind::Arrow(arrow) => self.arrow(
                arrow,
                inner.span,
                ParamSource::Supplied { args, method },
                None,
            ),
            ExpressionKind::Identifier(ident) => {
                match self
                    .scopes
                    .resolve(&ident.name)
                    .and_then(|id| self.scopes.get(id))
                    .map(|binding| binding.slot.clone())
                {
                    Some(Slot::Function(function)) => {
                        self.named_callback(function, ident, args, method)
                    }
                    None if conversions
                        && matches!(ident.name.as_str(), "String" | "Number" | "Boolean") =>
                    {
                        self.conversion_callback(ident, args, method)
                    }
                    _ => {
                        let kind = self.value(expression)?;
                        self.not_a_callback(expression, &kind, method);
                        None
                    }
                }
            }
            _ => {
                // `ids.map(macro.tasks.byId)` is E-UNCALLED from the read itself.
                let kind = self.value(expression)?;
                self.not_a_callback(expression, &kind, method);
                None
            }
        }
    }

    fn not_a_callback(&mut self, expression: &Expression, kind: &Kind, method: &str) {
        self.error(
            ErrorCode::Arg,
            expression.span,
            format!("{} where `{method}` takes a callback", describe(kind)),
            "a callback is an arrow function or the name of a function declared in the program",
            Some(format!("{method}((item) => …)")),
        );
    }

    /// `.map(String)`, `.filter(Boolean)`: the value passed must be data, or
    /// any value for `Boolean`.
    fn conversion_callback(
        &mut self,
        ident: &Ident,
        args: &CallbackArgs,
        method: &str,
    ) -> Option<Kind> {
        let first = args.supplied.first().cloned().unwrap_or(Kind::Nil);
        let result = match ident.name.as_str() {
            "Number" => Kind::Num,
            _ => Kind::Data,
        };

        if ident.name != "Boolean" && !first.is_data_like() {
            self.error(
                ErrorCode::Arg,
                ident.span,
                format!(
                    "`{}` given to `{method}` over {}",
                    ident.name,
                    describe(&first)
                ),
                "converting an SDK object to text or a number calls into it",
                Some(format!("{method}((item) => item.id)")),
            );
            return None;
        }

        Some(result)
    }

    /// A function name used as a callback: it must accept every supplied argument.
    fn named_callback(
        &mut self,
        function: FnId,
        ident: &Ident,
        args: &CallbackArgs,
        method: &str,
    ) -> Option<Kind> {
        let params = self.functions.get(function)?.params.clone();
        let mut ok = true;

        for (position, param) in params.iter().enumerate() {
            let supplied = args.supplied.get(position).unwrap_or(&args.rest);
            if !supplied.fits(&param.kind) {
                let expression = Expression {
                    kind: ExpressionKind::Identifier(ident.clone()),
                    span: ident.span,
                };
                self.misfit(
                    &expression,
                    supplied,
                    &param.kind,
                    &Expectation::Callback {
                        method: method.to_string(),
                        parameter: param.name.clone(),
                        position,
                    },
                );
                ok = false;
                break;
            }
        }

        let result = self.function_result(function);
        if ok { result } else { None }
    }

    /// K-THEN: `.then(f)`, `.then(f, g)`, `.catch(g)`, `.finally(h)` on `Promise(κ)`.
    fn then_call(
        &mut self,
        inner: &Kind,
        property: &Ident,
        arguments: &[Argument],
    ) -> Option<Kind> {
        let method = format!(".{}", property.name);

        match (property.name.as_str(), arguments) {
            ("then", [fulfilled]) => {
                let result = self.callback(
                    fulfilled,
                    &CallbackArgs::new(vec![inner.clone()]),
                    &method,
                    false,
                )?;
                Some(Kind::promise(result.awaited()))
            }
            ("then", [fulfilled, rejected]) => {
                let result = self.callback(
                    fulfilled,
                    &CallbackArgs::new(vec![inner.clone()]),
                    &method,
                    false,
                );
                let recovered = self.callback(
                    rejected,
                    &CallbackArgs::new(vec![Kind::Unknown]),
                    &method,
                    false,
                );
                let (result, recovered) = (result?.awaited(), recovered?.awaited());
                self.join_callback_results(&result, &recovered, property)
            }
            ("catch", [rejected]) => {
                let recovered = self.callback(
                    rejected,
                    &CallbackArgs::new(vec![Kind::Unknown]),
                    &method,
                    false,
                )?;
                self.join_callback_results(inner, &recovered.awaited(), property)
            }
            ("finally", [settled]) => {
                self.callback(settled, &CallbackArgs::new(Vec::new()), &method, false)?;
                Some(Kind::promise(inner.clone()))
            }
            (_, []) => {
                self.error(
                    ErrorCode::Arg,
                    property.span,
                    format!("`{method}` without a callback"),
                    format!("`{method}` takes a callback; without one it does nothing the checker can follow"),
                    Some(format!("{method}((value) => …)")),
                );
                None
            }
            _ => {
                self.wrong_arity(arguments, 1, &method, property.span);
                None
            }
        }
    }

    fn join_callback_results(&mut self, left: &Kind, right: &Kind, at: &Ident) -> Option<Kind> {
        match left.join(right) {
            Some(join) => Some(Kind::promise(join)),
            None => {
                self.error(
                    ErrorCode::Mixed,
                    at.span,
                    format!(
                        "a promise of {} on success and {} on failure",
                        describe(left),
                        describe(right)
                    ),
                    "a value is an SDK object or plain data, never either",
                    Some(
                        "return `null` from the failure handler: `.catch(() => null)`".to_string(),
                    ),
                );
                None
            }
        }
    }

    /// K-NOFN: an arrow in a position where functions are not values. The
    /// body is still analyzed so its calls are reported (A17).
    pub(super) fn misplaced_arrow(
        &mut self,
        arrow: &ArrowFunction,
        span: Span,
        place: Option<&str>,
    ) {
        self.function_value_error(span, place);
        self.arrow(arrow, span, ParamSource::Declared, None);
    }
}

/// The span of an argument, `...` included.
pub(super) fn argument_span(argument: &Argument) -> Span {
    match argument {
        Argument::Expression(expression) => expression.span,
        Argument::Spread { span, .. } => *span,
    }
}
