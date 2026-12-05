//! Cross-checks the parser's bracket scan against its tree: every `(` the
//! tree reads as a parenthesized expression must be one the scan matched to
//! the expression's `)` with no `=>` after it, and every arrow's parameter
//! list one the scan matched with `=>` after it.

use agent_language::ast::{
    Argument, ArrayElement, ArrowBody, BindingProperty, BindingTarget, Block, Expression,
    ExpressionKind, FormalParameter, Module, ModuleItem, PropertyDefinition, PropertyName,
    Statement, StatementKind,
};
use agent_language::scan_parenthesis;

/// Every disagreement between the scan and the tree of `module`.
pub fn disagreements(src: &str, module: &Module) -> Vec<String> {
    let mut walk = Walk {
        src,
        found: Vec::new(),
    };
    for item in &module.items {
        match item {
            ModuleItem::Export { function, .. } | ModuleItem::Function(function) => {
                walk.params(&function.params);
                walk.block(&function.body);
            }
            ModuleItem::Lexical(declaration) => {
                for binding in &declaration.bindings {
                    walk.target(&binding.target);
                    walk.optional(binding.init.as_ref());
                }
            }
        }
    }
    walk.found
}

struct Walk<'s> {
    src: &'s str,
    found: Vec<String>,
}

impl Walk<'_> {
    /// The offset of the first `(` at or after `from`, past white space and
    /// comments (after `async`).
    fn paren_after(&self, mut from: usize) -> Option<usize> {
        loop {
            let rest = self.src.get(from..)?;
            let trimmed = rest.trim_start();
            from += rest.len() - trimmed.len();
            if let Some(comment) = trimmed.strip_prefix("//") {
                from += 2 + comment.find(['\n', '\r', '\u{2028}', '\u{2029}'])?;
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                from += 4 + comment.find("*/")?;
            } else {
                return trimmed.starts_with('(').then_some(from);
            }
        }
    }

    fn expression(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Paren(inner) => {
                let open = expression.span.start;
                let close = expression.span.end - 1;
                match scan_parenthesis(self.src, open) {
                    Some((end, false)) if end == close => {}
                    other => self.found.push(format!(
                        "parenthesized expression at {open}..{close}: scan {other:?}"
                    )),
                }
                self.expression(inner);
            }
            ExpressionKind::Arrow(arrow) => {
                let start = expression.span.start;
                let open = if arrow.is_async {
                    self.paren_after(start + 5)
                } else {
                    self.paren_after(start)
                };
                if let Some(open) = open {
                    match scan_parenthesis(self.src, open) {
                        Some((_, true)) => {}
                        other => self
                            .found
                            .push(format!("arrow parameters at {open}: scan {other:?}")),
                    }
                }
                self.params(&arrow.params);
                match &arrow.body {
                    ArrowBody::Expression(body) => self.expression(body),
                    ArrowBody::Block(body) => self.block(body),
                }
            }
            ExpressionKind::Identifier(_)
            | ExpressionKind::Null
            | ExpressionKind::Boolean(_)
            | ExpressionKind::Number(_)
            | ExpressionKind::String(_)
            | ExpressionKind::Regex { .. } => {}
            ExpressionKind::Template(template) => {
                template.expressions.iter().for_each(|e| self.expression(e))
            }
            ExpressionKind::Array(elements) => {
                for element in elements {
                    match element {
                        ArrayElement::Expression(e) | ArrayElement::Spread { argument: e, .. } => {
                            self.expression(e)
                        }
                    }
                }
            }
            ExpressionKind::Object(properties) => {
                for property in properties {
                    match property {
                        PropertyDefinition::Shorthand(_) => {}
                        PropertyDefinition::Property { key, value, .. } => {
                            if let PropertyName::Computed { expression, .. } = key {
                                self.expression(expression);
                            }
                            self.expression(value);
                        }
                        PropertyDefinition::Spread { argument, .. } => self.expression(argument),
                    }
                }
            }
            ExpressionKind::Member { object, .. } => self.expression(object),
            ExpressionKind::Index { object, index, .. } => {
                self.expression(object);
                self.expression(index);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.expression(callee);
                self.arguments(arguments);
            }
            ExpressionKind::New { arguments, .. } => self.arguments(arguments),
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
            } => self.expression(inner),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test);
                self.expression(consequent);
                self.expression(alternate);
            }
            ExpressionKind::Assign { target, value, .. } => {
                self.expression(target);
                self.expression(value);
            }
        }
    }

    fn arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            match argument {
                Argument::Expression(e) | Argument::Spread { argument: e, .. } => {
                    self.expression(e)
                }
            }
        }
    }

    fn optional(&mut self, expression: Option<&Expression>) {
        if let Some(expression) = expression {
            self.expression(expression);
        }
    }

    fn params(&mut self, params: &[FormalParameter]) {
        for param in params {
            self.target(&param.target);
            self.optional(param.init.as_ref());
        }
    }

    fn target(&mut self, target: &BindingTarget) {
        match target {
            BindingTarget::Identifier(_) => {}
            BindingTarget::Object(pattern) => {
                for property in &pattern.properties {
                    match property {
                        BindingProperty::Single { init, .. } => self.optional(init.as_ref()),
                        BindingProperty::Property { value, .. } => {
                            self.target(&value.target);
                            self.optional(value.init.as_ref());
                        }
                    }
                }
            }
            BindingTarget::Array(pattern) => {
                for element in pattern.elements.iter().flatten() {
                    self.target(&element.target);
                    self.optional(element.init.as_ref());
                }
            }
        }
    }

    fn block(&mut self, block: &Block) {
        block
            .statements
            .iter()
            .for_each(|statement| self.statement(statement));
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Block(block) => self.block(block),
            StatementKind::Empty | StatementKind::Continue | StatementKind::Break => {}
            StatementKind::Expression(e) | StatementKind::Throw(e) => self.expression(e),
            StatementKind::Return(argument) => self.optional(argument.as_ref()),
            StatementKind::If {
                test,
                consequent,
                alternate,
            } => {
                self.expression(test);
                self.statement(consequent);
                if let Some(alternate) = alternate {
                    self.statement(alternate);
                }
            }
            StatementKind::While { test, body } => {
                self.expression(test);
                self.statement(body);
            }
            StatementKind::For {
                init,
                test,
                update,
                body,
            } => {
                for binding in &init.bindings {
                    self.target(&binding.target);
                    self.optional(binding.init.as_ref());
                }
                self.optional(test.as_ref());
                self.optional(update.as_ref());
                self.statement(body);
            }
            StatementKind::ForOf {
                binding,
                iterable,
                body,
                ..
            } => {
                self.target(binding);
                self.expression(iterable);
                self.statement(body);
            }
            StatementKind::Try {
                block,
                handler,
                finalizer,
            } => {
                self.block(block);
                if let Some(handler) = handler {
                    self.block(&handler.body);
                }
                if let Some(finalizer) = finalizer {
                    self.block(finalizer);
                }
            }
            StatementKind::Function(function) => {
                self.params(&function.params);
                self.block(&function.body);
            }
            StatementKind::Lexical(declaration) => {
                for binding in &declaration.bindings {
                    self.target(&binding.target);
                    self.optional(binding.init.as_ref());
                }
            }
        }
    }
}
