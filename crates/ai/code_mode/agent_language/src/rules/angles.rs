//! G4: within one bracket level of an expression, a binary `<` may not be
//! followed by a binary `>` unless an `&&`, `||` or `??` at that same level
//! lies between them (E-ANGLE). A pending `<` also reaches into brackets
//! opened after it (`(`, `[`, `{`, `${`, an arrow's body) until its own level
//! closes: there a `>` pairs with it when TypeScript could close type
//! arguments with it (see `closes_type_arguments`). Each template substitution is its own level. Operators are met in
//! text order by walking each binary node left operand, operator, right
//! operand.

use crate::ast::{
    Argument, ArrayElement, ArrowBody, BinaryOperator, BindingElement, BindingProperty,
    BindingTarget, Block, Expression, ExpressionKind, FormalParameter, FunctionDeclaration,
    LexicalDeclaration, Module, ModuleItem, PropertyDefinition, PropertyName, Statement,
    StatementKind,
};
use crate::diagnostic::{Diagnostic, ErrorCode, LineIndex};

/// One bracket level: where an unclosed `<` is, if any.
struct Level {
    /// Offset of the pending `<` of this level.
    less: Option<usize>,
    /// Offset of a pending `<` of an enclosing level.
    inherited: Option<usize>,
}

/// The walk over every expression.
struct Angles<'s> {
    /// The source, to locate operators.
    src: &'s str,
    /// For spans.
    lines: LineIndex,
    /// The pending `<` that new levels inherit.
    inherited: std::cell::Cell<Option<usize>>,
}

/// Checks G4 over the module.
pub(crate) fn check(module: &Module, src: &str) -> Result<(), Diagnostic> {
    let walk = Angles {
        src,
        lines: LineIndex::new(src),
        inherited: std::cell::Cell::new(None),
    };
    for item in &module.items {
        match item {
            ModuleItem::Export { function, .. } | ModuleItem::Function(function) => {
                walk.function(function)?
            }
            ModuleItem::Lexical(declaration) => walk.lexical(declaration)?,
        }
    }
    Ok(())
}

impl Angles<'_> {
    /// Offset of the operator `op` between two operands, skipping comments.
    fn operator_offset(&self, from: usize, to: usize, op: &str) -> usize {
        let gap = self.src.get(from..to).unwrap_or("");
        let mut index = 0;
        while index < gap.len() {
            let rest = gap.get(index..).unwrap_or("");
            if rest.starts_with("//") {
                index += rest
                    .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                    .unwrap_or(rest.len());
            } else if rest.starts_with("/*") {
                index += rest.find("*/").map_or(rest.len(), |end| end + 2);
            } else if rest.starts_with(op) {
                return from + index;
            } else {
                index += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        from
    }

    /// The E-ANGLE diagnostic for a `<` at `less` and a `>` at `greater`.
    fn refuse(&self, less: usize, greater: usize) -> Diagnostic {
        Diagnostic::new(
            ErrorCode::Angle,
            self.lines.span(less, greater + 1),
            format!("`{}`, a `<` comparison followed by a `>` comparison", self.src.get(less..greater + 1).unwrap_or("")),
            "TypeScript can read `< … >` here as type arguments, where JavaScript reads comparisons",
            Some("put each comparison in parentheses: `f((a < b), (c > d))`, and remove any type arguments from the call".to_string()),
        )
    }

    /// A new level, inheriting the pending `<` of the brackets around it.
    fn level(&self) -> Level {
        Level {
            less: None,
            inherited: self.inherited.get(),
        }
    }

    /// Walks a bracket opened inside `level`: its levels inherit `level`'s
    /// pending `<`.
    fn inside(
        &self,
        level: &Level,
        walk: impl FnOnce() -> Result<(), Diagnostic>,
    ) -> Result<(), Diagnostic> {
        let saved = self.inherited.replace(level.less.or(level.inherited));
        let result = walk();
        self.inherited.set(saved);
        result
    }

    /// Whether TypeScript could take the `>` at `greater` as the end of type
    /// arguments (`canFollowTypeArgumentsInExpression` in TypeScript 5.9):
    /// the next token is `(` or a template, or a line break precedes it, or
    /// it is a binary operator, or it cannot start an expression. A binary
    /// `>`'s right operand always starts an expression, so of the binary
    /// operators only those that can begin one here count: `/` (TypeScript
    /// scans a regular expression's `/` after `>` as division; `/=` is not a
    /// binary operator to it) and the words `as` and `satisfies`, which are
    /// plain names in JavaScript. `<`, `>`, `+` and `-` never close.
    fn closes_type_arguments(&self, greater: usize, right: &Expression) -> bool {
        let gap = self.src.get(greater + 1..right.span.start).unwrap_or("");
        let rest = self.src.get(right.span.start..).unwrap_or("");
        let word_end = rest
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '$'))
            .unwrap_or(rest.len());
        let word = rest.get(..word_end).unwrap_or("");

        rest.starts_with(['(', '`'])
            || (rest.starts_with('/') && !rest.starts_with("/="))
            || word == "as"
            || word == "satisfies"
            || gap.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
    }

    /// A function declaration's parameters and body: nothing pending reaches in.
    fn function(&self, function: &FunctionDeclaration) -> Result<(), Diagnostic> {
        let saved = self.inherited.replace(None);
        let result = self
            .parameters(&function.params)
            .and_then(|()| self.block(&function.body));
        self.inherited.set(saved);
        result
    }

    /// A parameter list: one bracket level.
    fn parameters(&self, params: &[FormalParameter]) -> Result<(), Diagnostic> {
        let mut level = self.level();
        for param in params {
            self.target(&param.target)?;
            if let Some(init) = &param.init {
                self.expression(init, &mut level)?;
            }
        }
        Ok(())
    }

    /// Defaults inside a binding pattern (each its own expression).
    fn target(&self, target: &BindingTarget) -> Result<(), Diagnostic> {
        match target {
            BindingTarget::Identifier(_) => Ok(()),
            BindingTarget::Object(pattern) => {
                for property in &pattern.properties {
                    match property {
                        BindingProperty::Single { init, .. } => self.root(init.as_ref())?,
                        BindingProperty::Property { value, .. } => self.element(value)?,
                    }
                }
                Ok(())
            }
            BindingTarget::Array(pattern) => {
                for element in pattern.elements.iter().flatten() {
                    self.element(element)?;
                }
                Ok(())
            }
        }
    }

    /// A `BindingElement`.
    fn element(&self, element: &BindingElement) -> Result<(), Diagnostic> {
        self.target(&element.target)?;
        self.root(element.init.as_ref())
    }

    /// An expression that starts a fresh level.
    fn root(&self, expression: Option<&Expression>) -> Result<(), Diagnostic> {
        match expression {
            Some(expression) => self.expression(expression, &mut self.level()),
            None => Ok(()),
        }
    }

    /// A lexical declaration's initializers.
    fn lexical(&self, declaration: &LexicalDeclaration) -> Result<(), Diagnostic> {
        for binding in &declaration.bindings {
            self.target(&binding.target)?;
            self.root(binding.init.as_ref())?;
        }
        Ok(())
    }

    /// A block's statements.
    fn block(&self, block: &Block) -> Result<(), Diagnostic> {
        block
            .statements
            .iter()
            .try_for_each(|statement| self.statement(statement))
    }

    /// A statement's expressions, each a fresh level.
    fn statement(&self, statement: &Statement) -> Result<(), Diagnostic> {
        match &statement.kind {
            StatementKind::Block(block) => self.block(block),
            StatementKind::Empty | StatementKind::Continue | StatementKind::Break => Ok(()),
            StatementKind::Expression(expression) | StatementKind::Throw(expression) => {
                self.root(Some(expression))
            }
            StatementKind::Return(argument) => self.root(argument.as_ref()),
            StatementKind::If {
                test,
                consequent,
                alternate,
            } => {
                self.root(Some(test))?;
                self.statement(consequent)?;
                match alternate {
                    Some(alternate) => self.statement(alternate),
                    None => Ok(()),
                }
            }
            StatementKind::While { test, body } => {
                self.root(Some(test))?;
                self.statement(body)
            }
            StatementKind::For {
                init,
                test,
                update,
                body,
            } => {
                self.lexical(init)?;
                self.root(test.as_ref())?;
                self.root(update.as_ref())?;
                self.statement(body)
            }
            StatementKind::ForOf {
                binding,
                iterable,
                body,
                ..
            } => {
                self.target(binding)?;
                self.root(Some(iterable))?;
                self.statement(body)
            }
            StatementKind::Try {
                block,
                handler,
                finalizer,
            } => {
                self.block(block)?;
                if let Some(handler) = handler {
                    self.block(&handler.body)?;
                }
                match finalizer {
                    Some(finalizer) => self.block(finalizer),
                    None => Ok(()),
                }
            }
            StatementKind::Function(function) => self.function(function),
            StatementKind::Lexical(declaration) => self.lexical(declaration),
        }
    }

    /// Call or `new` arguments: one fresh level for the whole list.
    fn arguments(&self, arguments: &[Argument]) -> Result<(), Diagnostic> {
        let mut level = self.level();
        for argument in arguments {
            match argument {
                Argument::Expression(expression)
                | Argument::Spread {
                    argument: expression,
                    ..
                } => {
                    self.expression(expression, &mut level)?;
                }
            }
        }
        Ok(())
    }

    /// An expression within `level`.
    fn expression(&self, expression: &Expression, level: &mut Level) -> Result<(), Diagnostic> {
        match &expression.kind {
            ExpressionKind::Identifier(_)
            | ExpressionKind::Null
            | ExpressionKind::Boolean(_)
            | ExpressionKind::Number(_)
            | ExpressionKind::String(_)
            | ExpressionKind::Regex { .. } => Ok(()),
            ExpressionKind::Template(template) => self.inside(level, || {
                template
                    .expressions
                    .iter()
                    .try_for_each(|substitution| self.root(Some(substitution)))
            }),
            ExpressionKind::Array(elements) => self.inside(level, || {
                let mut inner = self.level();
                for element in elements {
                    match element {
                        ArrayElement::Expression(e) | ArrayElement::Spread { argument: e, .. } => {
                            self.expression(e, &mut inner)?
                        }
                    }
                }
                Ok(())
            }),
            ExpressionKind::Object(properties) => self.inside(level, || {
                let mut inner = self.level();
                for property in properties {
                    match property {
                        PropertyDefinition::Shorthand(_) => {}
                        PropertyDefinition::Property { key, value, .. } => {
                            if let PropertyName::Computed { expression, .. } = key {
                                self.inside(&inner, || self.root(Some(expression)))?;
                            }
                            self.expression(value, &mut inner)?;
                        }
                        PropertyDefinition::Spread { argument, .. } => {
                            self.expression(argument, &mut inner)?
                        }
                    }
                }
                Ok(())
            }),
            ExpressionKind::Paren(inner) => self.inside(level, || self.root(Some(inner))),
            ExpressionKind::Arrow(arrow) => {
                self.inside(level, || self.parameters(&arrow.params))?;
                match &arrow.body {
                    ArrowBody::Expression(body) => self.expression(body, level),
                    ArrowBody::Block(body) => self.inside(level, || self.block(body)),
                }
            }
            ExpressionKind::Member { object, .. } => self.expression(object, level),
            ExpressionKind::Index { object, index, .. } => {
                self.expression(object, level)?;
                self.inside(level, || self.root(Some(index)))
            }
            ExpressionKind::Call { callee, arguments } => {
                self.expression(callee, level)?;
                self.inside(level, || self.arguments(arguments))
            }
            ExpressionKind::New { arguments, .. } => {
                self.inside(level, || self.arguments(arguments))
            }
            ExpressionKind::NonNull(inner)
            | ExpressionKind::Unary {
                argument: inner, ..
            }
            | ExpressionKind::Await(inner)
            | ExpressionKind::Update {
                argument: inner, ..
            }
            | ExpressionKind::InstanceOf { left: inner, .. }
            | ExpressionKind::As {
                expression: inner, ..
            } => self.expression(inner, level),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => {
                self.expression(left, level)?;
                match operator {
                    BinaryOperator::Less => {
                        if level.less.is_none() {
                            level.less =
                                Some(self.operator_offset(left.span.end, right.span.start, "<"));
                        }
                    }
                    BinaryOperator::Greater => {
                        let greater = self.operator_offset(left.span.end, right.span.start, ">");
                        if let Some(less) = level.less {
                            return Err(self.refuse(less, greater));
                        }
                        if let Some(less) = level.inherited
                            && self.closes_type_arguments(greater, right)
                        {
                            return Err(self.refuse(less, greater));
                        }
                    }
                    BinaryOperator::And | BinaryOperator::Or | BinaryOperator::Coalesce => {
                        level.less = None
                    }
                    _ => {}
                }
                self.expression(right, level)
            }
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test, level)?;
                self.expression(consequent, level)?;
                self.expression(alternate, level)
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.expression(target, level)?;
                self.expression(value, level)
            }
        }
    }
}
