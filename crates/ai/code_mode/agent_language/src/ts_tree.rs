//! Prints a [`Module`] in the tree-agreement format of
//! `crates/ai/code_mode/agent_language/tests/differential/TREE_FORMAT.md`: TypeScript's
//! syntax tree after type erasure, each node as `(Kind payload? child*)`, in
//! `ts.forEachChild` order. TypeScript's tree is the definition; this maps
//! each node of ours to the node TypeScript builds for the same text.

use std::fmt::Write as _;

use crate::ast::{
    Argument, ArrayBindingPattern, ArrayElement, ArrowBody, AssignOperator, BinaryOperator,
    BindingElement, BindingProperty, BindingTarget, Block, Expression, ExpressionKind,
    FormalParameter, FunctionDeclaration, JsString, LetOrConst, LexicalDeclaration,
    LiteralPropertyName, Module, ModuleItem, ObjectBindingPattern, PropertyDefinition,
    PropertyName, Statement, StatementKind, TemplateLiteral, UnaryOperator,
};

/// The module printed in the tree-agreement format, on one line.
pub fn print_module(module: &Module) -> String {
    let mut out = String::from("(SourceFile");
    for item in &module.items {
        out.push(' ');
        match item {
            ModuleItem::Export { function, .. } => function_declaration(&mut out, function, true),
            ModuleItem::Function(function) => function_declaration(&mut out, function, false),
            ModuleItem::Lexical(declaration) => variable_statement(&mut out, declaration),
        }
    }
    out.push(')');
    out
}

/// Opens a node: `(Kind`.
fn open(out: &mut String, kind: &str) {
    out.push('(');
    out.push_str(kind);
}

/// A bare token or keyword node: ` (Kind)`.
fn token(out: &mut String, kind: &str) {
    out.push_str(" (");
    out.push_str(kind);
    out.push(')');
}

/// ` (Identifier name)`.
fn identifier(out: &mut String, name: &str) {
    out.push_str(" (Identifier ");
    out.push_str(name);
    out.push(')');
}

/// A cooked string as `JSON.stringify` writes it, lone surrogates as
/// `\udXXX`.
fn json_string(value: &JsString) -> String {
    let mut out = String::from("\"");
    let mut units = value.units.iter().copied().peekable();
    while let Some(unit) = units.next() {
        let is_high = (0xD800..0xDC00).contains(&unit);
        let next_is_low = units
            .peek()
            .is_some_and(|next| (0xDC00..0xE000).contains(next));
        if is_high && next_is_low {
            let low = units.next().unwrap_or(0xDC00);
            let cp = 0x1_0000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
            continue;
        }
        match unit {
            0x22 => out.push_str("\\\""),
            0x5C => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0C => out.push_str("\\f"),
            0x0A => out.push_str("\\n"),
            0x0D => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0x00..=0x1F | 0xD800..=0xDFFF => {
                let _ = write!(out, "\\u{unit:04x}");
            }
            _ => out.push(char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}')),
        }
    }
    out.push('"');
    out
}

/// ` (StringLiteral "…")`.
fn string_literal(out: &mut String, value: &JsString) {
    out.push_str(" (StringLiteral ");
    out.push_str(&json_string(value));
    out.push(')');
}

/// ` (NumericLiteral <IEEE-754 bits>)`.
fn numeric_literal(out: &mut String, value: f64) {
    let _ = write!(out, " (NumericLiteral {:016x})", value.to_bits());
}

/// A `FunctionDeclaration`.
fn function_declaration(out: &mut String, function: &FunctionDeclaration, exported: bool) {
    open(out, "FunctionDeclaration");
    if exported {
        token(out, "ExportKeyword");
    }
    if function.is_async {
        token(out, "AsyncKeyword");
    }
    identifier(out, &function.name.name);
    for param in &function.params {
        parameter(out, param);
    }
    out.push(' ');
    block(out, &function.body);
    out.push(')');
}

/// A `Parameter`.
fn parameter(out: &mut String, param: &FormalParameter) {
    out.push_str(" (Parameter ");
    binding_name(out, &param.target);
    if let Some(init) = &param.init {
        out.push(' ');
        expression(out, init);
    }
    out.push(')');
}

/// A binding name: an `Identifier` or a binding pattern node (no leading
/// space).
fn binding_name(out: &mut String, target: &BindingTarget) {
    match target {
        BindingTarget::Identifier(name) => {
            out.push_str("(Identifier ");
            out.push_str(&name.name);
            out.push(')');
        }
        BindingTarget::Object(pattern) => object_binding_pattern(out, pattern),
        BindingTarget::Array(pattern) => array_binding_pattern(out, pattern),
    }
}

/// An `ObjectBindingPattern`.
fn object_binding_pattern(out: &mut String, pattern: &ObjectBindingPattern) {
    open(out, "ObjectBindingPattern");
    for property in &pattern.properties {
        out.push_str(" (BindingElement");
        match property {
            BindingProperty::Single { name, init, .. } => {
                identifier(out, &name.name);
                if let Some(init) = init {
                    out.push(' ');
                    expression(out, init);
                }
            }
            BindingProperty::Property { key, value, .. } => {
                out.push(' ');
                literal_property_name(out, key);
                out.push(' ');
                binding_name(out, &value.target);
                if let Some(init) = &value.init {
                    out.push(' ');
                    expression(out, init);
                }
            }
        }
        out.push(')');
    }
    if let Some(rest) = &pattern.rest {
        out.push_str(" (BindingElement (DotDotDotToken)");
        identifier(out, &rest.name);
        out.push(')');
    }
    out.push(')');
}

/// An `ArrayBindingPattern`; holes are `OmittedExpression`.
fn array_binding_pattern(out: &mut String, pattern: &ArrayBindingPattern) {
    open(out, "ArrayBindingPattern");
    for element in &pattern.elements {
        match element {
            Some(element) => binding_element(out, element),
            None => token(out, "OmittedExpression"),
        }
    }
    if let Some(rest) = &pattern.rest {
        out.push_str(" (BindingElement (DotDotDotToken)");
        identifier(out, &rest.name);
        out.push(')');
    }
    out.push(')');
}

/// A `BindingElement` without a property name.
fn binding_element(out: &mut String, element: &BindingElement) {
    out.push_str(" (BindingElement ");
    binding_name(out, &element.target);
    if let Some(init) = &element.init {
        out.push(' ');
        expression(out, init);
    }
    out.push(')');
}

/// A `LiteralPropertyName` (no leading space).
fn literal_property_name(out: &mut String, key: &LiteralPropertyName) {
    let mut node = String::new();
    match key {
        LiteralPropertyName::Identifier(name) => identifier(&mut node, &name.name),
        LiteralPropertyName::String { value, .. } => string_literal(&mut node, value),
        LiteralPropertyName::Number { value, .. } => numeric_literal(&mut node, *value),
    }
    out.push_str(node.trim_start());
}

/// A `Block`.
fn block(out: &mut String, block: &Block) {
    open(out, "Block");
    for statement_node in &block.statements {
        out.push(' ');
        statement(out, statement_node);
    }
    out.push(')');
}

/// A `VariableStatement` holding a `VariableDeclarationList`.
fn variable_statement(out: &mut String, declaration: &LexicalDeclaration) {
    open(out, "VariableStatement");
    out.push(' ');
    variable_declaration_list(out, declaration);
    out.push(')');
}

/// A `VariableDeclarationList`.
fn variable_declaration_list(out: &mut String, declaration: &LexicalDeclaration) {
    open(out, "VariableDeclarationList");
    out.push_str(match declaration.kind {
        LetOrConst::Let => " let",
        LetOrConst::Const => " const",
    });
    for binding in &declaration.bindings {
        out.push_str(" (VariableDeclaration ");
        binding_name(out, &binding.target);
        if let Some(init) = &binding.init {
            out.push(' ');
            expression(out, init);
        }
        out.push(')');
    }
    out.push(')');
}

/// A statement (no leading space).
fn statement(out: &mut String, statement_node: &Statement) {
    match &statement_node.kind {
        StatementKind::Block(inner) => block(out, inner),
        StatementKind::Empty => out.push_str("(EmptyStatement)"),
        StatementKind::Expression(inner) => {
            open(out, "ExpressionStatement");
            out.push(' ');
            expression(out, inner);
            out.push(')');
        }
        StatementKind::If {
            test,
            consequent,
            alternate,
        } => {
            open(out, "IfStatement");
            out.push(' ');
            expression(out, test);
            out.push(' ');
            statement(out, consequent);
            if let Some(alternate) = alternate {
                out.push(' ');
                statement(out, alternate);
            }
            out.push(')');
        }
        StatementKind::While { test, body } => {
            open(out, "WhileStatement");
            out.push(' ');
            expression(out, test);
            out.push(' ');
            statement(out, body);
            out.push(')');
        }
        StatementKind::For {
            init,
            test,
            update,
            body,
        } => {
            open(out, "ForStatement");
            out.push(' ');
            variable_declaration_list(out, init);
            for part in [test, update].into_iter().flatten() {
                out.push(' ');
                expression(out, part);
            }
            out.push(' ');
            statement(out, body);
            out.push(')');
        }
        StatementKind::ForOf {
            is_await,
            kind,
            binding,
            iterable,
            body,
        } => {
            open(out, "ForOfStatement");
            if *is_await {
                token(out, "AwaitKeyword");
            }
            out.push_str(match kind {
                LetOrConst::Let => " (VariableDeclarationList let (VariableDeclaration ",
                LetOrConst::Const => " (VariableDeclarationList const (VariableDeclaration ",
            });
            binding_name(out, binding);
            out.push_str(")) ");
            expression(out, iterable);
            out.push(' ');
            statement(out, body);
            out.push(')');
        }
        StatementKind::Continue => out.push_str("(ContinueStatement)"),
        StatementKind::Break => out.push_str("(BreakStatement)"),
        StatementKind::Return(argument) => {
            open(out, "ReturnStatement");
            if let Some(argument) = argument {
                out.push(' ');
                expression(out, argument);
            }
            out.push(')');
        }
        StatementKind::Throw(argument) => {
            open(out, "ThrowStatement");
            out.push(' ');
            expression(out, argument);
            out.push(')');
        }
        StatementKind::Try {
            block: try_block,
            handler,
            finalizer,
        } => {
            open(out, "TryStatement");
            out.push(' ');
            block(out, try_block);
            if let Some(handler) = handler {
                out.push_str(" (CatchClause");
                if let Some(param) = &handler.param {
                    out.push_str(" (VariableDeclaration");
                    identifier(out, &param.name.name);
                    out.push(')');
                }
                out.push(' ');
                block(out, &handler.body);
                out.push(')');
            }
            if let Some(finalizer) = finalizer {
                out.push(' ');
                block(out, finalizer);
            }
            out.push(')');
        }
        StatementKind::Function(function) => function_declaration(out, function, false),
        StatementKind::Lexical(declaration) => variable_statement(out, declaration),
    }
}

/// The token node of a binary operator.
fn binary_token(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::Or => "BarBarToken",
        BinaryOperator::And => "AmpersandAmpersandToken",
        BinaryOperator::Coalesce => "QuestionQuestionToken",
        BinaryOperator::LooseEqual => "EqualsEqualsToken",
        BinaryOperator::LooseNotEqual => "ExclamationEqualsToken",
        BinaryOperator::StrictEqual => "EqualsEqualsEqualsToken",
        BinaryOperator::StrictNotEqual => "ExclamationEqualsEqualsToken",
        BinaryOperator::Less => "LessThanToken",
        BinaryOperator::Greater => "GreaterThanToken",
        BinaryOperator::LessEqual => "LessThanEqualsToken",
        BinaryOperator::GreaterEqual => "GreaterThanEqualsToken",
        BinaryOperator::Add => "PlusToken",
        BinaryOperator::Subtract => "MinusToken",
        BinaryOperator::Multiply => "AsteriskToken",
        BinaryOperator::Divide => "SlashToken",
        BinaryOperator::Remainder => "PercentToken",
        BinaryOperator::Exponent => "AsteriskAsteriskToken",
    }
}

/// The token node of an assignment operator.
fn assign_token(operator: AssignOperator) -> &'static str {
    match operator {
        AssignOperator::Assign => "EqualsToken",
        AssignOperator::Add => "PlusEqualsToken",
        AssignOperator::Subtract => "MinusEqualsToken",
        AssignOperator::Multiply => "AsteriskEqualsToken",
        AssignOperator::Divide => "SlashEqualsToken",
        AssignOperator::Remainder => "PercentEqualsToken",
        AssignOperator::Exponent => "AsteriskAsteriskEqualsToken",
        AssignOperator::And => "AmpersandAmpersandEqualsToken",
        AssignOperator::Or => "BarBarEqualsToken",
        AssignOperator::Coalesce => "QuestionQuestionEqualsToken",
    }
}

/// Call or `new` arguments.
fn arguments(out: &mut String, list: &[Argument]) {
    for argument in list {
        out.push(' ');
        match argument {
            Argument::Expression(inner) => expression(out, inner),
            Argument::Spread { argument, .. } => {
                open(out, "SpreadElement");
                out.push(' ');
                expression(out, argument);
                out.push(')');
            }
        }
    }
}

/// A template: `NoSubstitutionTemplateLiteral` or `TemplateExpression`.
fn template(out: &mut String, literal: &TemplateLiteral) {
    let mut quasis = literal.quasis.iter();
    let head = quasis
        .next()
        .map(|q| json_string(&q.cooked))
        .unwrap_or_else(|| "\"\"".to_string());
    if literal.expressions.is_empty() {
        out.push_str("(NoSubstitutionTemplateLiteral ");
        out.push_str(&head);
        out.push(')');
        return;
    }
    out.push_str("(TemplateExpression (TemplateHead ");
    out.push_str(&head);
    out.push(')');
    let count = literal.expressions.len();
    for (index, (inner, quasi)) in literal.expressions.iter().zip(quasis).enumerate() {
        out.push_str(" (TemplateSpan ");
        expression(out, inner);
        out.push_str(if index + 1 == count {
            " (TemplateTail "
        } else {
            " (TemplateMiddle "
        });
        out.push_str(&json_string(&quasi.cooked));
        out.push_str("))");
    }
    out.push(')');
}

/// An expression (no leading space). `as` and `!` print as their operand.
fn expression(out: &mut String, node: &Expression) {
    match &node.kind {
        ExpressionKind::Identifier(name) => {
            out.push_str("(Identifier ");
            out.push_str(&name.name);
            out.push(')');
        }
        ExpressionKind::Null => out.push_str("(NullKeyword)"),
        ExpressionKind::Boolean(true) => out.push_str("(TrueKeyword)"),
        ExpressionKind::Boolean(false) => out.push_str("(FalseKeyword)"),
        ExpressionKind::Number(value) => {
            let _ = write!(out, "(NumericLiteral {:016x})", value.to_bits());
        }
        ExpressionKind::String(value) => {
            out.push_str("(StringLiteral ");
            out.push_str(&json_string(value));
            out.push(')');
        }
        ExpressionKind::Regex { pattern, flags } => {
            let source = JsString::from_text(&format!("/{pattern}/{flags}"));
            out.push_str("(RegularExpressionLiteral ");
            out.push_str(&json_string(&source));
            out.push(')');
        }
        ExpressionKind::Template(literal) => template(out, literal),
        ExpressionKind::Array(elements) => {
            open(out, "ArrayLiteralExpression");
            for element in elements {
                out.push(' ');
                match element {
                    ArrayElement::Expression(inner) => expression(out, inner),
                    ArrayElement::Spread { argument, .. } => {
                        open(out, "SpreadElement");
                        out.push(' ');
                        expression(out, argument);
                        out.push(')');
                    }
                }
            }
            out.push(')');
        }
        ExpressionKind::Object(properties) => {
            open(out, "ObjectLiteralExpression");
            for property in properties {
                out.push(' ');
                object_property(out, property);
            }
            out.push(')');
        }
        ExpressionKind::Paren(inner) => {
            open(out, "ParenthesizedExpression");
            out.push(' ');
            expression(out, inner);
            out.push(')');
        }
        ExpressionKind::Arrow(arrow) => {
            open(out, "ArrowFunction");
            if arrow.is_async {
                token(out, "AsyncKeyword");
            }
            for param in &arrow.params {
                parameter(out, param);
            }
            token(out, "EqualsGreaterThanToken");
            out.push(' ');
            match &arrow.body {
                ArrowBody::Expression(inner) => expression(out, inner),
                ArrowBody::Block(body) => block(out, body),
            }
            out.push(')');
        }
        ExpressionKind::Member {
            object,
            property,
            optional,
        } => {
            open(out, "PropertyAccessExpression");
            out.push(' ');
            expression(out, object);
            if *optional {
                token(out, "QuestionDotToken");
            }
            identifier(out, &property.name);
            out.push(')');
        }
        ExpressionKind::Index {
            object,
            index,
            optional,
        } => {
            open(out, "ElementAccessExpression");
            out.push(' ');
            expression(out, object);
            if *optional {
                token(out, "QuestionDotToken");
            }
            out.push(' ');
            expression(out, index);
            out.push(')');
        }
        ExpressionKind::Call {
            callee,
            arguments: list,
        } => {
            open(out, "CallExpression");
            out.push(' ');
            expression(out, callee);
            arguments(out, list);
            out.push(')');
        }
        ExpressionKind::NonNull(inner) => expression(out, inner),
        ExpressionKind::New {
            callee,
            arguments: list,
            ..
        } => {
            open(out, "NewExpression");
            identifier(out, &callee.name);
            arguments(out, list);
            out.push(')');
        }
        ExpressionKind::Unary { operator, argument } => {
            if *operator == UnaryOperator::Typeof {
                open(out, "TypeOfExpression");
            } else {
                open(out, "PrefixUnaryExpression ");
                out.push_str(operator.as_str());
            }
            out.push(' ');
            expression(out, argument);
            out.push(')');
        }
        ExpressionKind::Await(argument) => {
            open(out, "AwaitExpression");
            out.push(' ');
            expression(out, argument);
            out.push(')');
        }
        ExpressionKind::Update {
            operator,
            prefix,
            argument,
        } => {
            open(
                out,
                if *prefix {
                    "PrefixUnaryExpression "
                } else {
                    "PostfixUnaryExpression "
                },
            );
            out.push_str(operator.as_str());
            out.push(' ');
            expression(out, argument);
            out.push(')');
        }
        ExpressionKind::Binary {
            operator,
            left,
            right,
        } => {
            open(out, "BinaryExpression");
            out.push(' ');
            expression(out, left);
            token(out, binary_token(*operator));
            out.push(' ');
            expression(out, right);
            out.push(')');
        }
        ExpressionKind::InstanceOf { left, right } => {
            open(out, "BinaryExpression");
            out.push(' ');
            expression(out, left);
            token(out, "InstanceOfKeyword");
            identifier(out, &right.name);
            out.push(')');
        }
        ExpressionKind::As {
            expression: inner, ..
        } => expression(out, inner),
        ExpressionKind::Conditional {
            test,
            consequent,
            alternate,
        } => {
            open(out, "ConditionalExpression");
            out.push(' ');
            expression(out, test);
            token(out, "QuestionToken");
            out.push(' ');
            expression(out, consequent);
            token(out, "ColonToken");
            out.push(' ');
            expression(out, alternate);
            out.push(')');
        }
        ExpressionKind::Assign {
            operator,
            target,
            value,
        } => {
            open(out, "BinaryExpression");
            out.push(' ');
            expression(out, target);
            token(out, assign_token(*operator));
            out.push(' ');
            expression(out, value);
            out.push(')');
        }
    }
}

/// An object literal member (no leading space).
fn object_property(out: &mut String, property: &PropertyDefinition) {
    match property {
        PropertyDefinition::Shorthand(name) => {
            open(out, "ShorthandPropertyAssignment");
            identifier(out, &name.name);
            out.push(')');
        }
        PropertyDefinition::Property { key, value, .. } => {
            open(out, "PropertyAssignment");
            out.push(' ');
            match key {
                PropertyName::Literal(literal) => literal_property_name(out, literal),
                PropertyName::Computed {
                    expression: inner, ..
                } => {
                    open(out, "ComputedPropertyName");
                    out.push(' ');
                    expression(out, inner);
                    out.push(')');
                }
            }
            out.push(' ');
            expression(out, value);
            out.push(')');
        }
        PropertyDefinition::Spread { argument, .. } => {
            open(out, "SpreadAssignment");
            out.push(' ');
            expression(out, argument);
            out.push(')');
        }
    }
}
