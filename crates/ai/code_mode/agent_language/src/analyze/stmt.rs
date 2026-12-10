//! Statements and bindings: K-BIND, K-BIND-T, K-PENDING's writes, K-ASSIGN,
//! K-ASSIGN-M, K-DESTRUCT, K-FOR, K-TRY, K-THROW and K-FLOAT.

use super::Analyzer;
use super::annot::property_name;
use super::expect::{Expectation, Holds};
use super::expr::strip_parens;
use super::function::ParamSource;
use super::messages::describe;
use super::scope::Slot;
use crate::ast::{
    AssignOperator, BinaryOperator, BindingElement, BindingProperty, BindingTarget, Expression,
    ExpressionKind, Ident, LetOrConst, LexicalDeclaration, LiteralPropertyName, Statement,
    StatementKind,
};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::Kind;

impl Analyzer<'_> {
    /// A statement list: its function declarations are hoisted (their
    /// signatures collected), then the statements are analyzed in order.
    pub(super) fn block_statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            if let StatementKind::Function(function) = &statement.kind {
                self.register_function(function);
            }
        }

        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Block(block) => {
                self.scopes.push();
                self.block_statements(&block.statements);
                self.scopes.pop();
            }
            StatementKind::Empty | StatementKind::Continue | StatementKind::Break => {}
            StatementKind::Expression(expression) => self.expression_statement(expression),
            StatementKind::If {
                test,
                consequent,
                alternate,
            } => {
                self.test(test);
                self.statement(consequent);
                if let Some(alternate) = alternate {
                    self.statement(alternate);
                }
            }
            StatementKind::While { test, body } => {
                self.test(test);
                self.statement(body);
            }
            StatementKind::For {
                init,
                test,
                update,
                body,
            } => {
                self.scopes.push();
                self.lexical(init);
                if let Some(test) = test {
                    self.test(test);
                }
                if let Some(update) = update {
                    self.expression_statement(update);
                }
                self.statement(body);
                self.scopes.pop();
            }
            StatementKind::ForOf {
                is_await,
                kind,
                binding,
                iterable,
                body,
            } => {
                // K-FOR
                self.scopes.push();
                let element = self.iteration(iterable, *is_await);
                self.destructure(binding, element, iterable.span, *kind == LetOrConst::Let);
                self.statement(body);
                self.scopes.pop();
            }
            StatementKind::Return(argument) => {
                self.return_value(argument.as_ref(), statement.span);
            }
            StatementKind::Throw(argument) => self.throw(argument),
            StatementKind::Try {
                block,
                handler,
                finalizer,
            } => {
                self.scopes.push();
                self.block_statements(&block.statements);
                self.scopes.pop();

                // K-TRY: the caught value is `Unknown`, whatever its annotation.
                if let Some(handler) = handler {
                    self.scopes.push();
                    if let Some(param) = &handler.param {
                        self.scopes.declare(
                            &param.name.name,
                            param.name.span,
                            false,
                            Slot::Value {
                                kind: Kind::Unknown,
                                decided: None,
                            },
                        );
                    }
                    self.block_statements(&handler.body.statements);
                    self.scopes.pop();
                }

                if let Some(finalizer) = finalizer {
                    self.scopes.push();
                    self.block_statements(&finalizer.statements);
                    self.scopes.pop();
                }
            }
            StatementKind::Function(function) => self.function_declaration(function, false),
            StatementKind::Lexical(declaration) => self.lexical(declaration),
        }
    }

    /// The test of `if`, `while`, `for`: any value kind but a promise (E-AWAITTEST).
    fn test(&mut self, test: &Expression) {
        let Some(kind) = self.non_fixing_test(test) else {
            return;
        };

        if let Kind::Promise(_) = kind {
            let text = self.text(test.span);
            self.error(
                ErrorCode::AwaitTest,
                test.span,
                format!("a promise used as a test (`{text}`)"),
                "a promise is always true; the test would not wait for its value",
                Some(format!("await it: `(await {text})`")),
            );
        }
    }

    /// A test reads any value kind, `Raw` included; `!x` leaves `x` pending.
    fn non_fixing_test(&mut self, test: &Expression) -> Option<Kind> {
        self.expr(test)
    }

    /// K-FLOAT and the statement forms: assignments, updates, and logical
    /// expressions whose value is dropped (no join needed).
    pub(super) fn expression_statement(&mut self, expression: &Expression) {
        let inner = strip_parens(expression);

        let kinds: Vec<Option<Kind>> = match &inner.kind {
            ExpressionKind::Assign {
                operator,
                target,
                value,
            } => {
                self.assign(*operator, target, value);
                return;
            }
            ExpressionKind::Update { argument, .. } => {
                self.update(argument);
                return;
            }
            ExpressionKind::Binary {
                operator: BinaryOperator::And | BinaryOperator::Or | BinaryOperator::Coalesce,
                left,
                right,
            } => vec![self.value(left), self.value(right)],
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.non_fixing(test);
                vec![self.value(consequent), self.value(alternate)]
            }
            _ => vec![self.value(expression)],
        };

        let floats = kinds
            .iter()
            .flatten()
            .any(|kind| matches!(kind, Kind::Promise(_)));
        if floats {
            let text = self.text(inner.span);
            let label = match &self.last_sdk_call {
                Some((span, label))
                    if span.start >= inner.span.start
                        && span.end <= inner.span.end
                        && !label.is_empty() =>
                {
                    label.clone()
                }
                _ => text.clone(),
            };
            self.error(
                ErrorCode::Float,
                inner.span,
                format!("`{label}` started and not awaited"),
                "every started call must finish before main returns",
                Some(format!("await {text};")),
            );
        }
    }

    /// K-ASSIGN and K-ASSIGN-M.
    fn assign(&mut self, operator: AssignOperator, target: &Expression, value: &Expression) {
        let target = strip_parens(target);

        match &target.kind {
            ExpressionKind::Identifier(ident) => self.assign_name(operator, ident, value),
            ExpressionKind::Member {
                object, property, ..
            } => {
                self.assign_member(operator, object, Some(property), None, value, target.span);
            }
            ExpressionKind::Index { object, index, .. } => {
                self.assign_member(operator, object, None, Some(index), value, target.span);
            }
            _ => {
                self.expr(value);
                self.error(
                    ErrorCode::Assign,
                    target.span,
                    format!("an assignment to `{}`", self.text(target.span)),
                    "only a `let` name or a member of plain data can be assigned",
                    None,
                );
            }
        }
    }

    /// K-ASSIGN: `x = e;`, `x += e;`, `x ??= e;`.
    fn assign_name(&mut self, operator: AssignOperator, ident: &Ident, value: &Expression) {
        let Some(id) = self.scopes.resolve(&ident.name) else {
            self.expr(value);
            self.not_assignable(ident);
            return;
        };
        let Some(binding) = self.scopes.get(id).cloned() else {
            return;
        };

        if !binding.mutable {
            self.expr(value);
            self.not_assignable(ident);
            return;
        }

        let logical = matches!(
            operator,
            AssignOperator::Assign
                | AssignOperator::And
                | AssignOperator::Or
                | AssignOperator::Coalesce
        );

        match binding.slot {
            // K-PENDING: `x = e` fixes a pending `x` to the kind of `e`.
            Slot::Pending { .. } if logical => {
                let Some(kind) = self.value(value) else {
                    return;
                };
                let how = format!("where `{}` was assigned", self.text(value.span));
                self.fix_pending(id, kind, ident.span, how);
            }
            Slot::Pending { .. } => {
                self.fix_pending(
                    id,
                    Kind::Data,
                    ident.span,
                    "where it was used as plain data".to_string(),
                );
                self.compound(
                    operator,
                    &Kind::Data,
                    ident,
                    value,
                    Holds::Declared(binding.declared),
                );
            }
            Slot::Value { kind, decided } => {
                let holds = match decided {
                    Some(decision) => Holds::Decided(decision),
                    None => Holds::Declared(binding.declared),
                };
                if logical {
                    let expectation = Expectation::Assigned {
                        name: ident.name.clone(),
                        holds,
                    };
                    self.expect(value, &kind, &expectation);
                } else {
                    self.compound(operator, &kind, ident, value, holds);
                }
            }
            Slot::Poisoned => {
                self.expr(value);
            }
            Slot::Function(_) | Slot::Module => {
                self.expr(value);
                self.not_assignable(ident);
            }
        }
    }

    /// `x += e` and the other arithmetic assignments: data-like operands, and
    /// the result fits `x`.
    fn compound(
        &mut self,
        operator: AssignOperator,
        current: &Kind,
        ident: &Ident,
        value: &Expression,
        holds: Holds,
    ) {
        let Some(value_kind) = self.value(value) else {
            return;
        };

        if !current.is_data_like() {
            let target = Expression {
                kind: ExpressionKind::Identifier(ident.clone()),
                span: ident.span,
            };
            self.not_data(
                &target,
                current,
                &format!("`{}`", operator.as_str()),
                "arithmetic works on plain data",
            );
            return;
        }

        if !value_kind.is_data_like() {
            self.not_data(
                value,
                &value_kind,
                &format!("`{}`", operator.as_str()),
                "arithmetic works on plain data",
            );
            return;
        }

        let result = match operator {
            AssignOperator::Add if *current == Kind::Num && value_kind == Kind::Num => Kind::Num,
            AssignOperator::Add => Kind::Data,
            _ => Kind::Num,
        };

        if !result.fits(current) {
            self.misfit(
                value,
                &result,
                current,
                &Expectation::Assigned {
                    name: ident.name.clone(),
                    holds,
                },
            );
        }
    }

    fn not_assignable(&mut self, ident: &Ident) {
        self.error(
            ErrorCode::Assign,
            ident.span,
            format!("an assignment to `{}`", ident.name),
            "only a `let` binding is assigned",
            Some(format!("declare it with `let {}`", ident.name)),
        );
    }

    /// K-ASSIGN-M: `a.p = e;`, `a[k] = e;`.
    fn assign_member(
        &mut self,
        operator: AssignOperator,
        object: &Expression,
        property: Option<&Ident>,
        index: Option<&Expression>,
        value: &Expression,
        target_span: Span,
    ) {
        let Some(object_kind) = self.value(object) else {
            self.expr(value);
            return;
        };

        // A string-literal index is the member of that name.
        let literal_name = index.and_then(|index| match &strip_parens(index).kind {
            ExpressionKind::String(key) => Some(key.to_string_lossy()),
            _ => None,
        });
        if let (Some(name), Some(index)) = (&literal_name, index)
            && self.banned_key(name, index.span)
        {
            self.expr(value);
            return;
        }
        let name = property
            .map(|property| property.name.clone())
            .or(literal_name);
        let plain = operator == AssignOperator::Assign;

        match &object_kind {
            kind if kind.is_data_like() => {
                if let Some(index) = index {
                    self.data_like(index, "a computed key");
                }
                self.data_like(value, "a member of plain data");
            }
            Kind::List(element) if index.is_some() && name.is_none() => {
                if let Some(index) = index
                    && let Some(key) = self.value(index)
                    && !matches!(key, Kind::Num | Kind::Nil)
                {
                    self.not_index(index);
                    self.expr(value);
                    return;
                }
                let element = element.as_ref().clone();
                if plain {
                    let expectation = Expectation::Stored {
                        target: self.text(object.span),
                        holds: self.holds_of(object),
                    };
                    self.expect(value, &element, &expectation);
                } else {
                    self.data_like(value, "an element");
                    if !element.is_data_like() {
                        self.member_not_assignable(object, &object_kind, target_span);
                    }
                }
            }
            Kind::Record(fields) if name.is_some() => {
                let field = name.as_deref().and_then(|name| fields.get(name)).cloned();
                match field {
                    Some(kind) if plain => {
                        let expectation = Expectation::Stored {
                            target: self.text(target_span),
                            holds: self.holds_of(object),
                        };
                        self.expect(value, &kind, &expectation);
                    }
                    Some(_) => {
                        self.expr(value);
                        self.member_not_assignable(object, &object_kind, target_span);
                    }
                    None => {
                        self.data_like(value, "a field of plain data");
                    }
                }
            }
            other => {
                let other = other.clone();
                self.expr(value);
                self.member_not_assignable(object, &other, target_span);
            }
        }
    }

    fn not_index(&mut self, index: &Expression) {
        let text = self.text(index.span);
        self.error(
            ErrorCode::Key,
            index.span,
            format!("`[{text}]` with a key that is not a number"),
            "an array of SDK objects is written by numeric index",
            Some(format!("use `[Number({text})]`")),
        );
    }

    fn member_not_assignable(&mut self, object: &Expression, kind: &Kind, target_span: Span) {
        let text = self.text(object.span);
        self.error(
            ErrorCode::Assign,
            target_span,
            format!("a write into {} (`{text}`)", describe(kind)),
            "no member of an SDK object, an array literal of mixed kinds, a built-in, the module or a function is ever assigned",
            Some(match kind {
                Kind::Obj(_) => "use the SDK method that changes it".to_string(),
                _ => "build a new value instead".to_string(),
            }),
        );
    }

    /// `x++`, `x--`, and on a member of plain data.
    fn update(&mut self, argument: &Expression) {
        let target = strip_parens(argument);

        match &target.kind {
            ExpressionKind::Identifier(ident) => {
                let binding = self
                    .scopes
                    .resolve(&ident.name)
                    .and_then(|id| self.scopes.get(id).cloned().map(|binding| (id, binding)));
                match binding {
                    Some((_, binding)) if !binding.mutable => self.not_assignable(ident),
                    Some((id, binding)) => match binding.slot {
                        Slot::Pending { .. } => {
                            self.fix_pending(
                                id,
                                Kind::Data,
                                ident.span,
                                "where it was counted".to_string(),
                            );
                        }
                        Slot::Value { kind, .. } if !kind.is_data_like() => {
                            self.not_data(
                                target,
                                &kind,
                                "`++`/`--`",
                                "arithmetic works on plain data",
                            );
                        }
                        Slot::Value { .. } | Slot::Poisoned => {}
                        Slot::Function(_) | Slot::Module => self.not_assignable(ident),
                    },
                    None => self.not_assignable(ident),
                }
            }
            ExpressionKind::Member { object, .. } | ExpressionKind::Index { object, .. } => {
                if let ExpressionKind::Index { index, .. } = &target.kind {
                    self.value(index);
                }
                match self.value(object) {
                    Some(kind) if kind.is_data_like() => {}
                    Some(kind) => self.member_not_assignable(object, &kind, target.span),
                    None => {}
                }
            }
            _ => {
                self.expr(target);
            }
        }
    }

    /// K-THROW: data, or a caught value rethrown.
    fn throw(&mut self, argument: &Expression) {
        let Some(kind) = self.value(argument) else {
            return;
        };

        if kind.is_data_like() || kind == Kind::Unknown {
            return;
        }

        self.not_data(
            argument,
            &kind,
            "`throw`",
            "only plain data, `new Error(…)` or a caught value is thrown; anything else arrives in a `catch` unknown",
        );
    }

    /// K-FOR: the kind of the loop variable.
    fn iteration(&mut self, iterable: &Expression, is_await: bool) -> Option<Kind> {
        let kind = self.value(iterable)?;
        let text = self.text(iterable.span);

        let element = match &kind {
            Kind::Stream(element) if is_await => element.as_ref().clone(),
            Kind::List(element) if is_await => element.awaited(),
            Kind::Tuple(positions) if is_await => {
                let awaited: Vec<Kind> = positions.iter().map(Kind::awaited).collect();
                self.join_positions(&awaited, iterable.span)?
            }
            kind if kind.is_data_like() => Kind::Data,
            Kind::List(element) => element.as_ref().clone(),
            Kind::Tuple(positions) => self.join_positions(positions, iterable.span)?,
            other => {
                let (why, write) = match other {
                    Kind::Stream(_) => (
                        "a stream is read with `for await`".to_string(),
                        format!("for await (const item of {text}) {{ … }}"),
                    ),
                    Kind::Promise(_) => (
                        "a promise is not a list; its value may be".to_string(),
                        format!("for (const item of await {text}) {{ … }}"),
                    ),
                    _ => (
                        "only plain data, lists and SDK streams are iterated".to_string(),
                        "iterate over a list the SDK returns".to_string(),
                    ),
                };
                self.error(
                    ErrorCode::Iterate,
                    iterable.span,
                    format!("{} in `for…of`", describe(other)),
                    why,
                    Some(write),
                );
                return None;
            }
        };

        Some(element)
    }

    /// K-BIND, K-BIND-T and K-DESTRUCT for each binding of a declaration.
    pub(super) fn lexical(&mut self, declaration: &LexicalDeclaration) {
        let mutable = declaration.kind == LetOrConst::Let;

        for binding in &declaration.bindings {
            match (&binding.target, &binding.type_annotation, &binding.init) {
                // K-FN: `const f = (…) => …;`
                (BindingTarget::Identifier(ident), None, Some(init))
                    if !mutable && matches!(strip_parens(init).kind, ExpressionKind::Arrow(_)) =>
                {
                    if let ExpressionKind::Arrow(arrow) = &strip_parens(init).kind {
                        self.const_arrow(ident, arrow, init.span);
                    }
                }
                // K-BIND
                (BindingTarget::Identifier(ident), None, init) => {
                    self.declaring = Some(ident.name.clone());
                    let kind = match init {
                        // A `Raw` initializer only for `const` (K-RAW).
                        Some(init) if mutable => self.value(init),
                        Some(init) => self.expr(init),
                        None => Some(Kind::Nil),
                    };
                    self.declaring = None;
                    self.bind_name(ident, kind, mutable, !mutable);
                }
                // K-BIND-T
                (BindingTarget::Identifier(ident), Some(annotation), init) => {
                    let declared = self.annotation(annotation);
                    let mut ok = declared.is_some();

                    if let Some(init) = init {
                        if let ExpressionKind::Arrow(arrow) = &strip_parens(init).kind {
                            self.misplaced_arrow(arrow, init.span, None);
                            ok = false;
                        } else if let Some(declared) = &declared {
                            self.declaring = Some(ident.name.clone());
                            ok &= self.expect(
                                init,
                                declared,
                                &Expectation::Annotated {
                                    name: ident.name.clone(),
                                },
                            );
                            self.declaring = None;
                        } else {
                            self.expr(init);
                        }
                    }

                    let slot = match declared {
                        Some(kind) if ok => Slot::Value {
                            kind,
                            decided: None,
                        },
                        _ => Slot::Poisoned,
                    };
                    self.scopes.declare(&ident.name, ident.span, mutable, slot);
                }
                // K-DESTRUCT
                (pattern, annotation, init) => {
                    let Some(init) = init else {
                        self.destructure(pattern, None, binding.span, mutable);
                        continue;
                    };

                    let kind = match annotation {
                        Some(annotation) => {
                            let declared = self.annotation(annotation);
                            match declared {
                                Some(declared) => {
                                    let fits = self.expect(
                                        init,
                                        &declared,
                                        &Expectation::Annotated {
                                            name: self.text(binding.span),
                                        },
                                    );
                                    fits.then_some(declared)
                                }
                                None => {
                                    self.expr(init);
                                    None
                                }
                            }
                        }
                        None => self.value(init),
                    };

                    self.destructure(pattern, kind, init.span, mutable);
                }
            }
        }
    }

    /// K-FN for `const f = (…) => …;`: the name is a function from here on,
    /// so the body may call it (recursion uses K-FN-FWD).
    fn const_arrow(&mut self, ident: &Ident, arrow: &crate::ast::ArrowFunction, span: Span) {
        let params = {
            // Signatures come from the parameters alone (annotations, defaults).
            let declaration = crate::ast::FunctionDeclaration {
                is_async: arrow.is_async,
                name: ident.clone(),
                params: arrow.params.clone(),
                return_type: None,
                body: crate::ast::Block {
                    statements: Vec::new(),
                    span,
                },
                span,
            };
            self.register_function(&declaration)
        };

        self.arrow(arrow, span, ParamSource::Declared, Some(params));
    }

    /// Binds one name to a kind: `Nil`/`Empty` starts are pending (K-PENDING),
    /// a `let` holding `Num` stays `Num` only under numeric writes (K-BIND).
    pub(super) fn bind_name(
        &mut self,
        ident: &Ident,
        kind: Option<Kind>,
        mutable: bool,
        allow_raw: bool,
    ) {
        let slot = match kind {
            None => Slot::Poisoned,
            Some(Kind::Raw) if !allow_raw => {
                self.error(
                    ErrorCode::Raw,
                    ident.span,
                    format!("`{}` bound to a field named like a built-in method", ident.name),
                    "on a string or array that field would be a function, and data must never hold one",
                    Some("declare it with `const`, or read it as `String(…)`".to_string()),
                );
                Slot::Poisoned
            }
            Some(start @ (Kind::Nil | Kind::Empty)) if !self.binding_parameters => {
                Slot::Pending { start }
            }
            Some(Kind::Num) if mutable && self.non_numeric_writes.contains(&ident.name) => {
                Slot::Value {
                    kind: Kind::Data,
                    decided: None,
                }
            }
            Some(kind) => Slot::Value {
                kind,
                decided: None,
            },
        };

        self.scopes.declare(&ident.name, ident.span, mutable, slot);
    }

    /// K-DESTRUCT: each property is the member read `e.p`, each element `e[i]`.
    pub(super) fn destructure(
        &mut self,
        target: &BindingTarget,
        kind: Option<Kind>,
        source: Span,
        mutable: bool,
    ) {
        match target {
            BindingTarget::Identifier(ident) => self.bind_name(ident, kind, mutable, !mutable),
            BindingTarget::Object(pattern) => {
                let mut named: Vec<String> = Vec::new();

                for property in &pattern.properties {
                    match property {
                        BindingProperty::Single { name, init, .. } => {
                            named.push(name.name.clone());
                            if self.banned_key(&name.name, name.span) {
                                continue;
                            }
                            let read = kind
                                .as_ref()
                                .and_then(|kind| self.read_member(source, kind, name));
                            let read = self.with_default(read, init.as_ref());
                            self.bind_name(name, read, mutable, !mutable);
                        }
                        BindingProperty::Property { key, value, .. } => {
                            let read = match key {
                                LiteralPropertyName::Number {
                                    value: number,
                                    span,
                                } => {
                                    named.push(super::annot::number_key(*number));
                                    kind.as_ref().and_then(|kind| {
                                        self.literal_index(source, kind, *number, *span)
                                    })
                                }
                                _ => {
                                    let ident = Ident {
                                        name: property_name(key),
                                        span: key.span(),
                                    };
                                    named.push(ident.name.clone());
                                    if self.banned_key(&ident.name, ident.span) {
                                        continue;
                                    }
                                    kind.as_ref()
                                        .and_then(|kind| self.read_member(source, kind, &ident))
                                }
                            };
                            self.element_binding(value, read, mutable);
                        }
                    }
                }

                if let Some(rest) = &pattern.rest {
                    let rest_kind = match &kind {
                        Some(kind) if kind.is_data_like() => Some(Kind::Data),
                        Some(Kind::Record(fields)) => {
                            let remaining = fields
                                .iter()
                                .filter(|(name, _)| !named.contains(name))
                                .map(|(name, kind)| (name.clone(), kind.clone()))
                                .collect();
                            Some(Kind::record(remaining))
                        }
                        Some(other) => {
                            let at = Expression {
                                kind: ExpressionKind::Identifier(rest.clone()),
                                span: rest.span,
                            };
                            self.spread_error(&at, other);
                            None
                        }
                        None => None,
                    };
                    self.bind_name(rest, rest_kind, mutable, false);
                }
            }
            BindingTarget::Array(pattern) => {
                for (position, element) in pattern.elements.iter().enumerate() {
                    let Some(element) = element else {
                        continue;
                    };
                    let read = kind.as_ref().and_then(|kind| {
                        self.literal_index(source, kind, position as f64, element.span)
                    });
                    self.element_binding(element, read, mutable);
                }

                if let Some(rest) = &pattern.rest {
                    let rest_kind = match &kind {
                        Some(kind) if kind.is_data_like() => Some(Kind::Data),
                        Some(Kind::List(element)) => Some(Kind::List(element.clone())),
                        Some(Kind::Tuple(positions)) => {
                            let remaining: Vec<Kind> = positions
                                .iter()
                                .skip(pattern.elements.len())
                                .cloned()
                                .collect();
                            self.join_positions(&remaining, rest.span).map(Kind::list)
                        }
                        Some(other) => {
                            let at = Expression {
                                kind: ExpressionKind::Identifier(rest.clone()),
                                span: rest.span,
                            };
                            self.spread_error(&at, other);
                            None
                        }
                        None => None,
                    };
                    self.bind_name(rest, rest_kind, mutable, false);
                }
            }
        }
    }

    /// A nested `BindingElement`: a name or pattern with an optional default.
    fn element_binding(&mut self, element: &BindingElement, read: Option<Kind>, mutable: bool) {
        let read = self.with_default(read, element.init.as_ref());
        self.destructure(&element.target, read, element.span, mutable);
    }

    /// A destructuring default: data-like, joined with what is read.
    fn with_default(&mut self, read: Option<Kind>, default: Option<&Expression>) -> Option<Kind> {
        let Some(default) = default else {
            return read;
        };

        let default_ok = self.data_like(default, "a destructuring default");
        let read = read?;
        if !default_ok {
            return None;
        }

        match read.join(&Kind::Data) {
            Some(join) => Some(join),
            None => {
                self.error(
                    ErrorCode::Mixed,
                    default.span,
                    format!("a default of plain data for {}", describe(&read)),
                    "a value is an SDK object or plain data, never either",
                    Some("use `null` as the default".to_string()),
                );
                None
            }
        }
    }

    /// `e[i]` with a numeric literal `i` (K-INDEX, for array patterns).
    fn literal_index(&mut self, source: Span, kind: &Kind, index: f64, at: Span) -> Option<Kind> {
        match kind {
            kind if kind.is_data_like() => Some(Kind::Data),
            Kind::List(element) => Some(element.as_ref().clone()),
            Kind::Tuple(positions) => {
                let in_range =
                    index >= 0.0 && index.fract() == 0.0 && index < positions.len() as f64;
                Some(if in_range {
                    positions.get(index as usize).cloned().unwrap_or(Kind::Nil)
                } else {
                    Kind::Nil
                })
            }
            other => {
                let text = self.text(source);
                self.error(
                    ErrorCode::Index,
                    at,
                    format!("an array pattern on {} (`{text}`)", describe(other)),
                    "only plain data and lists are read by position",
                    Some(match other {
                        Kind::Obj(_) => "name the members you need: `const { id } = …`".to_string(),
                        Kind::Promise(_) => {
                            format!("await it first: `const [first] = await {text}`")
                        }
                        _ => "read it another way".to_string(),
                    }),
                );
                None
            }
        }
    }
}
