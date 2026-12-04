//! K-BIND's syntactic pre-scan: the `let` names written other than by `++`,
//! `--`, `+= n` or `-= n` with a numeric literal `n`. A `let` initialized
//! with a number keeps the kind `Num` only when its name is not among them.
//!
//! The scan is by name over the whole program, so a write to a shadowing
//! binding of the same name also counts: that only turns a `Num` into `Data`.

use super::Analyzer;
use crate::ast::{
    Argument, ArrayElement, ArrowBody, AssignOperator, BindingElement, BindingProperty,
    BindingTarget, Block, Expression, ExpressionKind, FormalParameter, FunctionDeclaration,
    LexicalDeclaration, Module, ModuleItem, PropertyDefinition, PropertyName, Statement,
    StatementKind,
};

impl Analyzer<'_> {
    pub(super) fn prescan_module(&mut self, module: &Module) {
        for item in &module.items {
            match item {
                ModuleItem::Export { function, .. } | ModuleItem::Function(function) => {
                    self.prescan_function(function)
                }
                ModuleItem::Lexical(declaration) => self.prescan_lexical(declaration),
            }
        }
    }

    fn prescan_function(&mut self, function: &FunctionDeclaration) {
        self.prescan_params(&function.params);
        self.prescan_block(&function.body);
    }

    fn prescan_params(&mut self, params: &[FormalParameter]) {
        for param in params {
            self.prescan_target(&param.target);
            if let Some(init) = &param.init {
                self.prescan_expression(init);
            }
        }
    }

    fn prescan_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.prescan_statement(statement);
        }
    }

    fn prescan_lexical(&mut self, declaration: &LexicalDeclaration) {
        for binding in &declaration.bindings {
            self.prescan_target(&binding.target);
            if let Some(init) = &binding.init {
                self.prescan_expression(init);
            }
        }
    }

    fn prescan_target(&mut self, target: &BindingTarget) {
        match target {
            BindingTarget::Identifier(_) => {}
            BindingTarget::Object(pattern) => {
                for property in &pattern.properties {
                    match property {
                        BindingProperty::Single { init, .. } => {
                            if let Some(init) = init {
                                self.prescan_expression(init);
                            }
                        }
                        BindingProperty::Property { value, .. } => self.prescan_element(value),
                    }
                }
            }
            BindingTarget::Array(pattern) => {
                for element in pattern.elements.iter().flatten() {
                    self.prescan_element(element);
                }
            }
        }
    }

    fn prescan_element(&mut self, element: &BindingElement) {
        self.prescan_target(&element.target);
        if let Some(init) = &element.init {
            self.prescan_expression(init);
        }
    }

    fn prescan_statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Block(block) => self.prescan_block(block),
            StatementKind::Empty | StatementKind::Continue | StatementKind::Break => {}
            StatementKind::Expression(expression) | StatementKind::Throw(expression) => {
                self.prescan_expression(expression);
            }
            StatementKind::If {
                test,
                consequent,
                alternate,
            } => {
                self.prescan_expression(test);
                self.prescan_statement(consequent);
                if let Some(alternate) = alternate {
                    self.prescan_statement(alternate);
                }
            }
            StatementKind::While { test, body } => {
                self.prescan_expression(test);
                self.prescan_statement(body);
            }
            StatementKind::For {
                init,
                test,
                update,
                body,
            } => {
                self.prescan_lexical(init);
                for expression in [test, update].into_iter().flatten() {
                    self.prescan_expression(expression);
                }
                self.prescan_statement(body);
            }
            StatementKind::ForOf {
                binding,
                iterable,
                body,
                ..
            } => {
                self.prescan_target(binding);
                self.prescan_expression(iterable);
                self.prescan_statement(body);
            }
            StatementKind::Return(argument) => {
                if let Some(argument) = argument {
                    self.prescan_expression(argument);
                }
            }
            StatementKind::Try {
                block,
                handler,
                finalizer,
            } => {
                self.prescan_block(block);
                if let Some(handler) = handler {
                    self.prescan_block(&handler.body);
                }
                if let Some(finalizer) = finalizer {
                    self.prescan_block(finalizer);
                }
            }
            StatementKind::Function(function) => self.prescan_function(function),
            StatementKind::Lexical(declaration) => self.prescan_lexical(declaration),
        }
    }

    fn prescan_arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            match argument {
                Argument::Expression(expression)
                | Argument::Spread {
                    argument: expression,
                    ..
                } => {
                    self.prescan_expression(expression);
                }
            }
        }
    }

    fn prescan_expression(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Identifier(_)
            | ExpressionKind::Null
            | ExpressionKind::Boolean(_)
            | ExpressionKind::Number(_)
            | ExpressionKind::String(_)
            | ExpressionKind::Regex { .. } => {}
            ExpressionKind::Template(template) => {
                for substitution in &template.expressions {
                    self.prescan_expression(substitution);
                }
            }
            ExpressionKind::Array(elements) => {
                for element in elements {
                    match element {
                        ArrayElement::Expression(expression)
                        | ArrayElement::Spread {
                            argument: expression,
                            ..
                        } => {
                            self.prescan_expression(expression);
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
                                self.prescan_expression(expression);
                            }
                            self.prescan_expression(value);
                        }
                        PropertyDefinition::Spread { argument, .. } => {
                            self.prescan_expression(argument)
                        }
                    }
                }
            }
            ExpressionKind::Arrow(arrow) => {
                self.prescan_params(&arrow.params);
                match &arrow.body {
                    ArrowBody::Expression(body) => self.prescan_expression(body),
                    ArrowBody::Block(block) => self.prescan_block(block),
                }
            }
            ExpressionKind::Paren(inner)
            | ExpressionKind::NonNull(inner)
            | ExpressionKind::Await(inner)
            | ExpressionKind::Unary {
                argument: inner, ..
            }
            | ExpressionKind::Update {
                argument: inner, ..
            }
            | ExpressionKind::Member { object: inner, .. }
            | ExpressionKind::InstanceOf { left: inner, .. }
            | ExpressionKind::As {
                expression: inner, ..
            } => self.prescan_expression(inner),
            ExpressionKind::Index { object, index, .. } => {
                self.prescan_expression(object);
                self.prescan_expression(index);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.prescan_expression(callee);
                self.prescan_arguments(arguments);
            }
            ExpressionKind::New { arguments, .. } => self.prescan_arguments(arguments),
            ExpressionKind::Binary { left, right, .. } => {
                self.prescan_expression(left);
                self.prescan_expression(right);
            }
            ExpressionKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                self.prescan_expression(test);
                self.prescan_expression(consequent);
                self.prescan_expression(alternate);
            }
            ExpressionKind::Assign {
                operator,
                target,
                value,
            } => {
                if let ExpressionKind::Identifier(ident) = &super::expr::strip_parens(target).kind {
                    let numeric_step =
                        matches!(operator, AssignOperator::Add | AssignOperator::Subtract)
                            && matches!(value.kind, ExpressionKind::Number(_));
                    if !numeric_step {
                        self.non_numeric_writes.insert(ident.name.clone());
                    }
                }
                self.prescan_expression(target);
                self.prescan_expression(value);
            }
        }
    }
}
