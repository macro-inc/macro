//! Name resolution and the rules that need it: S1-S5, G3, the scope early
//! errors of G6. (The shape of a callee, E-CALLEE, is the analyzer's.)
//!
//! Scoping is JavaScript's: a block's `let`, `const` and function
//! declarations are collected when the block is entered (function
//! declarations are usable anywhere in it; `let`/`const` only after their
//! declaration in the text, closures included), and inner scopes shadow
//! outer ones.

use std::collections::HashMap;

use super::builtins::{self, Arity};
use super::context::CONTEXT_NAMES;
use crate::ast::{
    Argument, ArrayElement, ArrowBody, ArrowFunction, BindingElement, BindingProperty,
    BindingTarget, Block, Expression, ExpressionKind, FormalParameter, FunctionDeclaration, Ident,
    LetOrConst, LexicalDeclaration, Module, ModuleItem, PropertyDefinition, PropertyName,
    Statement, StatementKind,
};
use crate::diagnostic::{Diagnostic, ErrorCode, Span};

/// What declared a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingKind {
    /// `let`.
    Let,
    /// `const`.
    Const,
    /// A function or arrow parameter, or a name main receives.
    Parameter,
    /// A function declaration.
    Function,
    /// A `catch` parameter.
    Catch,
}

impl BindingKind {
    /// Words for messages.
    fn describe(self) -> &'static str {
        match self {
            Self::Let => "a `let`",
            Self::Const => "a `const`",
            Self::Parameter => "a parameter",
            Self::Function => "a function",
            Self::Catch => "a caught value",
        }
    }
}

/// A declared name.
#[derive(Debug, Clone)]
struct Binding {
    /// What declared it.
    kind: BindingKind,
    /// Where it is declared.
    span: Span,
    /// Uses before this offset are before the declaration (0: hoisted).
    usable_from: usize,
    /// While its own initializer is walked: the function depth there.
    initializing_at: Option<u32>,
}

/// One scope.
#[derive(Debug, Default)]
struct Scope {
    /// The names declared directly in it.
    names: HashMap<String, Binding>,
}

/// Where an expression stands, for G3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    /// Inside another expression.
    Value,
    /// The whole expression of an `ExpressionStatement`, or a `for` update.
    Statement,
}

/// The function being walked.
#[derive(Debug, Clone, Copy)]
struct FunctionFrame {
    /// `async`.
    is_async: bool,
    /// Loops around the current point, inside this function.
    loops: u32,
    /// Walking the parameter list, where `await` may not appear even in an
    /// `async` function.
    in_parameters: bool,
}

/// The walk.
struct Walker {
    /// Innermost last.
    scopes: Vec<Scope>,
    /// Innermost last; empty at the top level.
    functions: Vec<FunctionFrame>,
}

/// The result of a rule check.
type Checked = Result<(), Diagnostic>;

/// Checks the rules over the whole module.
pub(crate) fn check(module: &Module) -> Checked {
    let mut walker = Walker {
        scopes: vec![Scope::default()],
        functions: Vec::new(),
    };

    for item in &module.items {
        match item {
            ModuleItem::Export { function, .. } => {
                walker.declare(&function.name, BindingKind::Function, true)?
            }
            ModuleItem::Function(function) => {
                walker.declare(&function.name, BindingKind::Function, false)?
            }
            ModuleItem::Lexical(declaration) => walker.declare_lexical(declaration)?,
        }
    }
    for item in &module.items {
        match item {
            ModuleItem::Export { function, .. } => walker.function(function, true)?,
            ModuleItem::Function(function) => walker.function(function, false)?,
            ModuleItem::Lexical(declaration) => walker.lexical(declaration)?,
        }
    }
    Ok(())
}

/// Every name a binding target declares.
fn bound_names(target: &BindingTarget) -> Vec<&Ident> {
    let mut names = Vec::new();
    collect_names(target, &mut names);
    names
}

/// Collects the names of a binding target.
fn collect_names<'t>(target: &'t BindingTarget, names: &mut Vec<&'t Ident>) {
    match target {
        BindingTarget::Identifier(name) => names.push(name),
        BindingTarget::Object(pattern) => {
            for property in &pattern.properties {
                match property {
                    BindingProperty::Single { name, .. } => names.push(name),
                    BindingProperty::Property { value, .. } => collect_names(&value.target, names),
                }
            }
            names.extend(pattern.rest.iter());
        }
        BindingTarget::Array(pattern) => {
            for element in pattern.elements.iter().flatten() {
                collect_names(&element.target, names);
            }
            names.extend(pattern.rest.iter());
        }
    }
}

impl Walker {
    /// The function depth.
    fn depth(&self) -> u32 {
        u32::try_from(self.functions.len()).unwrap_or(u32::MAX)
    }

    /// Declares `name` in the innermost scope (S3, G6).
    fn declare_at(
        &mut self,
        name: &Ident,
        kind: BindingKind,
        usable_from: usize,
        is_main: bool,
    ) -> Checked {
        if name.name == "arguments" || name.name == "eval" {
            return Err(Diagnostic::new(
                ErrorCode::Reserved,
                name.span,
                format!("`{}` as a name", name.name),
                format!("`{}` cannot be declared in strict code", name.name),
                Some("choose another name".to_string()),
            ));
        }
        if builtins::is_builtin(&name.name) || (name.name == "main" && !is_main) {
            return Err(Diagnostic::new(
                ErrorCode::Rebind,
                name.span,
                format!("a declaration of `{}`", name.name),
                if name.name == "main" {
                    "`main` is the function the host calls; the name stays fixed".to_string()
                } else {
                    format!(
                        "`{}` is a built-in name, and built-in names stay fixed",
                        name.name
                    )
                },
                Some("choose another name".to_string()),
            ));
        }
        let Some(scope) = self.scopes.last_mut() else {
            return Ok(());
        };
        if let Some(existing) = scope.names.get(&name.name) {
            return Err(Diagnostic::new(
                ErrorCode::Redeclare,
                name.span,
                format!(
                    "`{}` declared again (already {} declared at {}:{})",
                    name.name,
                    existing.kind.describe(),
                    existing.span.line,
                    existing.span.col
                ),
                "a name is declared once in a scope",
                Some("choose another name, or assign to the existing `let`".to_string()),
            ));
        }
        scope.names.insert(
            name.name.clone(),
            Binding {
                kind,
                span: name.span,
                usable_from,
                initializing_at: None,
            },
        );
        Ok(())
    }

    /// Declares a name usable after its own text (or anywhere, for functions).
    fn declare(&mut self, name: &Ident, kind: BindingKind, is_main: bool) -> Checked {
        let usable_from = if kind == BindingKind::Function {
            0
        } else {
            name.span.end
        };
        self.declare_at(name, kind, usable_from, is_main)
    }

    /// Declares the names of a lexical declaration.
    fn declare_lexical(&mut self, declaration: &LexicalDeclaration) -> Checked {
        let kind = match declaration.kind {
            LetOrConst::Let => BindingKind::Let,
            LetOrConst::Const => BindingKind::Const,
        };
        for binding in &declaration.bindings {
            for name in bound_names(&binding.target) {
                self.declare(name, kind, false)?;
            }
        }
        Ok(())
    }

    /// Collects a block's declarations into the innermost scope.
    fn declare_block(&mut self, statements: &[Statement]) -> Checked {
        for statement in statements {
            match &statement.kind {
                StatementKind::Function(function) => {
                    self.declare(&function.name, BindingKind::Function, false)?
                }
                StatementKind::Lexical(declaration) => self.declare_lexical(declaration)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Marks names as being initialized (or done).
    fn set_initializing(&mut self, names: &[&Ident], initializing: bool) {
        let depth = self.depth();
        for name in names {
            let binding = self
                .scopes
                .iter_mut()
                .rev()
                .find_map(|scope| scope.names.get_mut(&name.name));
            if let Some(binding) = binding {
                binding.initializing_at = initializing.then_some(depth);
            }
        }
    }

    /// Resolves a reference (S1). `Ok(None)` is an undeclared name.
    fn resolve(&self, name: &Ident) -> Result<Option<&Binding>, Diagnostic> {
        let Some(binding) = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.names.get(&name.name))
        else {
            return Ok(None);
        };
        if name.span.start < binding.usable_from {
            return Err(Diagnostic::new(
                ErrorCode::Name,
                name.span,
                format!(
                    "`{}` used before its declaration at {}:{}",
                    name.name, binding.span.line, binding.span.col
                ),
                "a `const` or `let` is declared earlier in the text than every use of it, closures included",
                Some(format!(
                    "move the declaration of `{}` above this use",
                    name.name
                )),
            ));
        }
        if binding.initializing_at == Some(self.depth()) {
            return Err(Diagnostic::new(
                ErrorCode::Name,
                name.span,
                format!("`{}` used in its own initializer", name.name),
                "the value does not exist until its initializer has finished",
                Some("compute the value from other names first".to_string()),
            ));
        }
        Ok(Some(binding))
    }

    /// A reference used as a value: a declared name, or a built-in value.
    fn reference(&self, name: &Ident) -> Checked {
        if self.resolve(name)?.is_some() {
            return Ok(());
        }
        if builtins::VALUE_NAMES.contains(&name.name.as_str()) {
            return Ok(());
        }
        if builtins::is_builtin(&name.name) {
            return Err(not_value(
                name.span,
                &format!("`{}` used as a value", name.name),
                &name.name,
            ));
        }
        Err(undeclared(name, !self.functions.is_empty()))
    }

    /// Runs `body` in a fresh scope.
    fn scoped(&mut self, body: impl FnOnce(&mut Self) -> Checked) -> Checked {
        self.scopes.push(Scope::default());
        let result = body(self);
        self.scopes.pop();
        result
    }

    /// A function declaration's parameters and body.
    fn function(&mut self, function: &FunctionDeclaration, is_main: bool) -> Checked {
        self.functions.push(FunctionFrame {
            is_async: function.is_async,
            loops: 0,
            in_parameters: false,
        });
        let result = self.scoped(|walker| {
            if is_main {
                // G5 has checked the shape; the names come from the host.
                for param in &function.params {
                    for name in bound_names(&param.target) {
                        if CONTEXT_NAMES.contains(&name.name.as_str()) {
                            walker.declare_at(name, BindingKind::Parameter, 0, false)?;
                        }
                    }
                }
            } else {
                walker.parameters(&function.params)?;
            }
            walker.function_body(&function.body)
        });
        self.functions.pop();
        result
    }

    /// An arrow function.
    fn arrow(&mut self, arrow: &ArrowFunction) -> Checked {
        self.functions.push(FunctionFrame {
            is_async: arrow.is_async,
            loops: 0,
            in_parameters: false,
        });
        let result = self.scoped(|walker| {
            walker.parameters(&arrow.params)?;
            match &arrow.body {
                ArrowBody::Expression(body) => walker.expression(body, Position::Value),
                ArrowBody::Block(body) => walker.function_body(body),
            }
        });
        self.functions.pop();
        result
    }

    /// Declares parameters (duplicates are E-REDECLARE) and walks defaults.
    fn parameters(&mut self, params: &[FormalParameter]) -> Checked {
        for param in params {
            for name in bound_names(&param.target) {
                self.declare(name, BindingKind::Parameter, false)?;
            }
        }
        if let Some(frame) = self.functions.last_mut() {
            frame.in_parameters = true;
        }
        let result = self.parameter_defaults(params);
        if let Some(frame) = self.functions.last_mut() {
            frame.in_parameters = false;
        }
        result
    }

    /// Walks parameter defaults, each with its own names still initializing.
    fn parameter_defaults(&mut self, params: &[FormalParameter]) -> Checked {
        for param in params {
            let names = bound_names(&param.target);
            self.set_initializing(&names, true);
            let result = (|| {
                self.target_defaults(&param.target)?;
                match &param.init {
                    Some(init) => self.expression(init, Position::Value),
                    None => Ok(()),
                }
            })();
            self.set_initializing(&names, false);
            result?;
        }
        Ok(())
    }

    /// A function body: its own scope, where a declaration may not repeat a
    /// parameter's name (G6).
    fn function_body(&mut self, body: &Block) -> Checked {
        let parameters: HashMap<String, (Span, BindingKind)> = self
            .scopes
            .last()
            .map(|scope| {
                scope
                    .names
                    .iter()
                    .map(|(name, b)| (name.clone(), (b.span, b.kind)))
                    .collect()
            })
            .unwrap_or_default();
        self.scoped(|walker| {
            walker.declare_block(&body.statements)?;
            if let Some(scope) = walker.scopes.last() {
                let mut repeated: Vec<(&String, &Binding)> = scope
                    .names
                    .iter()
                    .filter(|(name, _)| parameters.contains_key(*name))
                    .collect();
                repeated.sort_by_key(|(_, binding)| binding.span.start);
                if let Some((name, binding)) = repeated.first() {
                    let (parameter, kind) = parameters
                        .get(*name)
                        .copied()
                        .unwrap_or((Span::default(), BindingKind::Parameter));
                    return Err(Diagnostic::new(
                        ErrorCode::Redeclare,
                        binding.span,
                        format!(
                            "`{name}` declared again (already {} declared at {}:{})",
                            kind.describe(),
                            parameter.line,
                            parameter.col
                        ),
                        "a name is declared once in a scope",
                        Some("choose another name, or use the parameter".to_string()),
                    ));
                }
            }
            walker.statements(&body.statements)
        })
    }

    /// Walks the defaults inside a binding pattern.
    fn target_defaults(&mut self, target: &BindingTarget) -> Checked {
        // In text order: each element's default, then its nested pattern; its
        // names are bound after that, so later defaults may use them.
        match target {
            BindingTarget::Identifier(_) => Ok(()),
            BindingTarget::Object(pattern) => {
                for property in &pattern.properties {
                    match property {
                        BindingProperty::Single { name, init, .. } => {
                            if let Some(init) = init {
                                self.expression(init, Position::Value)?;
                            }
                            self.set_initializing(&[name], false);
                        }
                        BindingProperty::Property { value, .. } => self.element_defaults(value)?,
                    }
                }
                Ok(())
            }
            BindingTarget::Array(pattern) => {
                for element in pattern.elements.iter().flatten() {
                    self.element_defaults(element)?;
                }
                Ok(())
            }
        }
    }

    /// One `BindingElement`: its default, its nested defaults, then its
    /// names are bound.
    fn element_defaults(&mut self, element: &BindingElement) -> Checked {
        if let Some(init) = &element.init {
            self.expression(init, Position::Value)?;
        }
        self.target_defaults(&element.target)?;
        self.set_initializing(&bound_names(&element.target), false);
        Ok(())
    }

    /// The initializers of a declaration whose names are already declared.
    fn lexical(&mut self, declaration: &LexicalDeclaration) -> Checked {
        for binding in &declaration.bindings {
            let names = bound_names(&binding.target);
            self.set_initializing(&names, true);
            let result = (|| {
                if let Some(init) = &binding.init {
                    self.expression(init, Position::Value)?;
                }
                self.target_defaults(&binding.target)
            })();
            self.set_initializing(&names, false);
            result?;
        }
        Ok(())
    }

    /// Statements of a block whose declarations are collected.
    fn statements(&mut self, statements: &[Statement]) -> Checked {
        statements
            .iter()
            .try_for_each(|statement| self.statement(statement))
    }

    /// A block: a fresh scope.
    fn block(&mut self, block: &Block) -> Checked {
        self.scoped(|walker| {
            walker.declare_block(&block.statements)?;
            walker.statements(&block.statements)
        })
    }

    /// Runs `body` one loop deeper.
    fn in_loop(&mut self, body: impl FnOnce(&mut Self) -> Checked) -> Checked {
        if let Some(frame) = self.functions.last_mut() {
            frame.loops += 1;
        }
        let result = body(self);
        if let Some(frame) = self.functions.last_mut() {
            frame.loops = frame.loops.saturating_sub(1);
        }
        result
    }

    /// Whether `await` may appear here (S5): directly inside an `async`
    /// function's body, not its parameter list.
    fn in_async(&self) -> bool {
        self.functions
            .last()
            .is_some_and(|frame| frame.is_async && !frame.in_parameters)
    }

    /// E-AWAIT.
    fn await_outside_async(&self, span: Span, found: &str) -> Diagnostic {
        let in_parameters = self
            .functions
            .last()
            .is_some_and(|frame| frame.in_parameters);
        let why = if in_parameters {
            "`await` may not appear in a function's parameter list, even an `async` function's"
        } else if self.functions.is_empty() {
            "`await` appears only inside an `async` function, and top-level code is not one"
        } else {
            "`await` appears only directly inside an `async` function; a nested function that is not `async` does not inherit it"
        };
        Diagnostic::new(
            ErrorCode::Await,
            span,
            found.to_string(),
            why,
            Some(if in_parameters {
                "make the parameter optional and await in the body: `async function f(x?: T) { const value = x ?? (await load()); … }`"
                    .to_string()
            } else {
                "mark the enclosing function `async`: `async (x) => …` or `async function f(…)`"
                    .to_string()
            }),
        )
    }

    /// One statement.
    fn statement(&mut self, statement: &Statement) -> Checked {
        match &statement.kind {
            StatementKind::Block(block) => self.block(block),
            StatementKind::Empty => Ok(()),
            StatementKind::Expression(expression) => {
                self.expression(expression, Position::Statement)
            }
            StatementKind::If {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test, Position::Value)?;
                self.statement(consequent)?;
                match alternate {
                    Some(alternate) => self.statement(alternate),
                    None => Ok(()),
                }
            }
            StatementKind::While { test, body } => {
                self.expression(test, Position::Value)?;
                self.in_loop(|walker| walker.statement(body))
            }
            StatementKind::For {
                init,
                test,
                update,
                body,
            } => self.scoped(|walker| {
                walker.declare_lexical(init)?;
                walker.lexical(init)?;
                if let Some(test) = test {
                    walker.expression(test, Position::Value)?;
                }
                if let Some(update) = update {
                    walker.expression(update, Position::Statement)?;
                }
                walker.in_loop(|walker| walker.statement(body))
            }),
            StatementKind::ForOf {
                is_await,
                kind,
                binding,
                iterable,
                body,
            } => {
                if *is_await && !self.in_async() {
                    return Err(self.await_outside_async(statement.span, "`for await`"));
                }
                self.scoped(|walker| {
                    let binding_kind = match kind {
                        LetOrConst::Let => BindingKind::Let,
                        LetOrConst::Const => BindingKind::Const,
                    };
                    let names = bound_names(binding);
                    for name in &names {
                        walker.declare(name, binding_kind, false)?;
                    }
                    walker.set_initializing(&names, true);
                    let result = walker.expression(iterable, Position::Value);
                    walker.set_initializing(&names, false);
                    result?;
                    walker.target_defaults(binding)?;
                    walker.in_loop(|walker| walker.statement(body))
                })
            }
            StatementKind::Continue | StatementKind::Break => {
                if self.functions.last().is_none_or(|frame| frame.loops == 0) {
                    let word = if matches!(statement.kind, StatementKind::Break) {
                        "break"
                    } else {
                        "continue"
                    };
                    return Err(Diagnostic::new(
                        ErrorCode::Break,
                        statement.span,
                        format!("`{word}` outside a loop"),
                        format!("`{word}` jumps within the loop around it, in the same function"),
                        Some(
                            "use `return` to leave a function, or move the statement into the loop"
                                .to_string(),
                        ),
                    ));
                }
                Ok(())
            }
            StatementKind::Return(argument) => match argument {
                Some(argument) => self.expression(argument, Position::Value),
                None => Ok(()),
            },
            StatementKind::Throw(argument) => self.expression(argument, Position::Value),
            StatementKind::Try {
                block,
                handler,
                finalizer,
            } => {
                self.block(block)?;
                if let Some(handler) = handler {
                    self.scoped(|walker| {
                        if let Some(param) = &handler.param {
                            walker.declare(&param.name, BindingKind::Catch, false)?;
                        }
                        walker.function_body(&handler.body)
                    })?;
                }
                match finalizer {
                    Some(finalizer) => self.block(finalizer),
                    None => Ok(()),
                }
            }
            StatementKind::Function(function) => self.function(function, false),
            StatementKind::Lexical(declaration) => self.lexical(declaration),
        }
    }

    /// An assignment or update target (S4, G6).
    fn assignment_target(&mut self, target: &Expression, operator: &str) -> Checked {
        match &target.kind {
            ExpressionKind::Identifier(name) => {
                let Some(binding) = self.resolve(name)? else {
                    if builtins::is_builtin(&name.name) {
                        return Err(assign_error(
                            target.span,
                            format!("`{operator}` on the built-in name `{}`", name.name),
                        ));
                    }
                    return Err(undeclared(name, !self.functions.is_empty()));
                };
                if binding.kind != BindingKind::Let {
                    return Err(Diagnostic::new(
                        ErrorCode::Assign,
                        target.span,
                        format!(
                            "`{operator}` on `{}`, {} (declared at {}:{})",
                            name.name,
                            binding.kind.describe(),
                            binding.span.line,
                            binding.span.col
                        ),
                        "only a `let` binding is assigned; constants, parameters, functions, loop constants and caught values keep their value",
                        Some(format!(
                            "declare it with `let {} = …;`, or use a new name",
                            name.name
                        )),
                    ));
                }
                Ok(())
            }
            ExpressionKind::Member { object, .. } | ExpressionKind::Index { object, .. } => {
                if let ExpressionKind::Identifier(name) = &object.kind
                    && builtins::is_builtin(&name.name)
                    && self.resolve(name)?.is_none()
                {
                    return Err(assign_error(
                        target.span,
                        format!("`{operator}` on a member of the built-in `{}`", name.name),
                    ));
                }
                self.expression(target, Position::Value)
            }
            _ => Err(assign_error(
                target.span,
                format!("`{operator}` on something that is not a name or member"),
            )),
        }
    }

    /// Checks one argument list, allowing `String`/`Number`/`Boolean` as the
    /// callback of `.map` / `.filter`.
    fn arguments(&mut self, arguments: &[Argument], conversion_callback: bool) -> Checked {
        for argument in arguments {
            match argument {
                Argument::Expression(expression) => {
                    if conversion_callback
                        && arguments.len() == 1
                        && let ExpressionKind::Identifier(name) = &expression.kind
                        && builtins::CONVERSIONS.contains(&name.name.as_str())
                        && self.resolve(name)?.is_none()
                    {
                        continue;
                    }
                    self.expression(expression, Position::Value)?;
                }
                Argument::Spread { argument, .. } => self.expression(argument, Position::Value)?,
            }
        }
        Ok(())
    }

    /// The built-in name an expression is, when it is an undeclared S2 name.
    fn builtin_name<'e>(
        &self,
        expression: &'e Expression,
    ) -> Result<Option<&'e Ident>, Diagnostic> {
        // `undefined`, `NaN` and `Infinity` are plain values: what is done
        // with them (a member, a call) is the analyzer's to judge.
        if let ExpressionKind::Identifier(name) = &expression.kind
            && builtins::is_builtin(&name.name)
            && !builtins::VALUE_NAMES.contains(&name.name.as_str())
            && self.resolve(name)?.is_none()
        {
            return Ok(Some(name));
        }
        Ok(None)
    }

    /// A call: E-CALLEE, the S2 call forms, then the parts.
    fn call(&mut self, call: &Expression, callee: &Expression, arguments: &[Argument]) -> Checked {
        let conversion_callback = matches!(
            &callee.kind,
            ExpressionKind::Member { property, .. } if builtins::CONVERSION_CALLBACK_METHODS.contains(&property.name.as_str())
        );

        match &callee.kind {
            ExpressionKind::Identifier(name) => {
                if let Some(name) = self.builtin_name(callee)? {
                    let fits = if builtins::CALLED_FUNCTIONS.contains(&name.name.as_str()) {
                        true
                    } else if builtins::CONVERSIONS.contains(&name.name.as_str()) {
                        Arity::One.accepts(arguments)
                    } else {
                        false
                    };
                    if !fits {
                        return Err(not_value(
                            call.span,
                            &format!("`{}(…)` with these arguments", name.name),
                            &name.name,
                        ));
                    }
                } else {
                    self.reference(name)?;
                }
            }
            ExpressionKind::Member {
                object,
                property,
                optional,
            } => {
                if let Some(name) = self.builtin_name(object)? {
                    if builtins::is_value_member(&name.name, &property.name) {
                        return Err(not_value(
                            call.span,
                            &format!(
                                "`{}.{}` called, which is a value, not a function",
                                name.name, property.name
                            ),
                            &name.name,
                        ));
                    }
                    match builtins::method_arity(&name.name, &property.name) {
                        Some(arity) if !*optional && arity.accepts(arguments) => {}
                        Some(_) => {
                            let count = arguments.len();
                            return Err(not_value(
                                call.span,
                                &format!(
                                    "`{}.{}` called with {count} argument{}{}",
                                    name.name,
                                    property.name,
                                    if count == 1 { "" } else { "s" },
                                    if *optional { " through `?.`" } else { "" }
                                ),
                                &name.name,
                            ));
                        }
                        None => return Err(unknown_member(name, property)),
                    }
                } else {
                    self.expression(object, Position::Value)?;
                }
            }
            _ => self.expression(callee, Position::Value)?,
        }
        self.arguments(arguments, conversion_callback)
    }

    /// One expression.
    fn expression(&mut self, expression: &Expression, position: Position) -> Checked {
        match &expression.kind {
            ExpressionKind::Identifier(name) => self.reference(name),
            ExpressionKind::Null
            | ExpressionKind::Boolean(_)
            | ExpressionKind::Number(_)
            | ExpressionKind::String(_)
            | ExpressionKind::Regex { .. } => Ok(()),
            ExpressionKind::Template(template) => template
                .expressions
                .iter()
                .try_for_each(|e| self.expression(e, Position::Value)),
            ExpressionKind::Array(elements) => {
                elements.iter().try_for_each(|element| match element {
                    ArrayElement::Expression(e) | ArrayElement::Spread { argument: e, .. } => {
                        self.expression(e, Position::Value)
                    }
                })
            }
            ExpressionKind::Object(properties) => {
                for property in properties {
                    match property {
                        PropertyDefinition::Shorthand(name) => self.reference(name)?,
                        PropertyDefinition::Property { key, value, .. } => {
                            if let PropertyName::Computed { expression, .. } = key {
                                self.expression(expression, Position::Value)?;
                            }
                            self.expression(value, Position::Value)?;
                        }
                        PropertyDefinition::Spread { argument, .. } => {
                            self.expression(argument, Position::Value)?
                        }
                    }
                }
                Ok(())
            }
            ExpressionKind::Paren(inner) | ExpressionKind::NonNull(inner) => {
                self.expression(inner, Position::Value)
            }
            ExpressionKind::As {
                expression: inner, ..
            } => self.expression(inner, Position::Value),
            ExpressionKind::Arrow(arrow) => self.arrow(arrow),
            ExpressionKind::Member {
                object,
                property,
                optional,
            } => {
                if let Some(name) = self.builtin_name(object)? {
                    if !*optional && builtins::is_value_member(&name.name, &property.name) {
                        return Ok(());
                    }
                    if builtins::method_arity(&name.name, &property.name).is_some() || *optional {
                        return Err(not_value(
                            expression.span,
                            &format!("`{}.{}` used without calling it", name.name, property.name),
                            &name.name,
                        ));
                    }
                    return Err(unknown_member(name, property));
                }
                self.expression(object, Position::Value)
            }
            ExpressionKind::Index { object, index, .. } => {
                if let Some(name) = self.builtin_name(object)? {
                    return Err(not_value(
                        object.span,
                        &format!("`{}[…]`", name.name),
                        &name.name,
                    ));
                }
                self.expression(object, Position::Value)?;
                self.expression(index, Position::Value)
            }
            ExpressionKind::Call { callee, arguments } => self.call(expression, callee, arguments),
            ExpressionKind::New {
                callee, arguments, ..
            } => {
                let arity = builtins::CONSTRUCTORS
                    .iter()
                    .find(|(name, _)| *name == callee.name)
                    .map_or(Arity::Any, |(_, arity)| *arity);
                if !arity.accepts(arguments) {
                    return Err(not_value(
                        expression.span,
                        &format!("`new {}` with {} arguments", callee.name, arguments.len()),
                        &callee.name,
                    ));
                }
                self.arguments(arguments, false)
            }
            ExpressionKind::Unary { argument, .. } => self.expression(argument, Position::Value),
            ExpressionKind::Await(argument) => {
                if !self.in_async() {
                    return Err(self.await_outside_async(expression.span, "`await`"));
                }
                self.expression(argument, Position::Value)
            }
            ExpressionKind::Update {
                operator, argument, ..
            } => {
                if position != Position::Statement {
                    return Err(sub_expression_assignment(
                        expression.span,
                        operator.as_str(),
                    ));
                }
                self.assignment_target(argument, operator.as_str())
            }
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left, Position::Value)?;
                self.expression(right, Position::Value)
            }
            ExpressionKind::InstanceOf { left, right } => {
                let is_error = right.name == "Error" && self.resolve(right)?.is_none();
                if !is_error {
                    return Err(Diagnostic::new(
                        ErrorCode::InstanceOf,
                        right.span,
                        format!("`instanceof {}`", right.name),
                        "`instanceof` is used only as `e instanceof Error`",
                        Some("test a field instead, e.g. `item.type === 'task'`".to_string()),
                    ));
                }
                self.expression(left, Position::Value)
            }
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test, Position::Value)?;
                self.expression(consequent, Position::Value)?;
                self.expression(alternate, Position::Value)
            }
            ExpressionKind::Assign {
                operator,
                target,
                value,
            } => {
                if position != Position::Statement {
                    return Err(sub_expression_assignment(
                        expression.span,
                        operator.as_str(),
                    ));
                }
                self.assignment_target(target, operator.as_str())?;
                self.expression(value, Position::Value)
            }
        }
    }
}

/// E-NOTVALUE for a built-in outside its forms.
fn not_value(span: Span, found: &str, name: &str) -> Diagnostic {
    Diagnostic::new(
        ErrorCode::NotValue,
        span,
        found.to_string(),
        format!(
            "a built-in name is not a value; `{name}` is used only as {}",
            builtins::forms(name)
        ),
        Some(format!(
            "write one of those forms: {}",
            builtins::forms(name)
        )),
    )
}

/// E-NAME for a member a built-in does not offer.
fn unknown_member(object: &Ident, property: &Ident) -> Diagnostic {
    Diagnostic::new(
        ErrorCode::Name,
        Span {
            end: property.span.end,
            ..object.span
        },
        format!(
            "`{}.{}`, which is not available",
            object.name, property.name
        ),
        format!(
            "only these forms of `{}` are available: {}",
            object.name,
            builtins::forms(&object.name)
        ),
        Some("use one of those forms, or move this work into `module`".to_string()),
    )
}

/// E-NAME for an undeclared name.
fn undeclared(name: &Ident, in_function: bool) -> Diagnostic {
    let write = match name.name.as_str() {
        "fetch" => {
            "use the SDK (`macro.web.fetch(url)` for web pages), or move the request into `module`"
                .to_string()
        }
        "macro" | "session" | "execution" | "module" => format!(
            "add `{}` to main's parameter (`export async function main({{ macro, {} }}: CodeContext)`), and pass it to helpers as a parameter",
            name.name, name.name
        ),
        "globalThis" | "window" | "self" | "Deno" | "process" | "eval" | "Function" | "Reflect"
        | "Proxy" | "Symbol" | "WebAssembly" | "setTimeout" | "setInterval" | "require"
        | "structuredClone" => {
            "this is not available; use the SDK, or move the work into `module`".to_string()
        }
        _ if in_function => format!(
            "declare it first (`const {} = …;`), or pass it as a parameter",
            name.name
        ),
        _ => format!("declare it first: `const {} = …;`", name.name),
    };
    Diagnostic::new(
        ErrorCode::Name,
        name.span,
        format!("`{}`, which is not declared in this program", name.name),
        "nothing is available here except `macro`, `session`, `execution`, `module` and the standard names (Promise, JSON, Object, Array, Math, Number, String, Boolean, Date, Map, Set, Error, console)",
        Some(write),
    )
}

/// E-ASSIGN for an invalid target.
fn assign_error(span: Span, found: String) -> Diagnostic {
    Diagnostic::new(
        ErrorCode::Assign,
        span,
        found,
        "only a `let` name or a member of plain data is assigned",
        Some("assign to a `let` name, or build a new value".to_string()),
    )
}

/// E-ASSIGN for G3.
fn sub_expression_assignment(span: Span, operator: &str) -> Diagnostic {
    Diagnostic::new(
        ErrorCode::Assign,
        span,
        format!("`{operator}` inside another expression"),
        "an assignment or update is a statement of its own, so every write is seen in order",
        Some("write it as its own statement: `x = …;`, then use `x`".to_string()),
    )
}
