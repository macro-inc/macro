//! 2.3 Binding identifiers, binding patterns and formal parameters.

use super::lexical::is_reserved;
use super::{PResult, Parser, cut};
use crate::ast::{
    ArrayBindingPattern, BindingElement, BindingProperty, BindingTarget, Expression,
    FormalParameter, Ident, LiteralPropertyName, ObjectBindingPattern,
};
use crate::diagnostic::ErrorCode;

impl<'a> Parser<'a> {
    /// `BindingIdentifier : Identifier` (not a `ReservedWord`: E-RESERVED).
    pub(crate) fn binding_identifier(&self, i: &'a str) -> PResult<'a, Ident> {
        let Some(word) = self.peek_word(i) else {
            return self.expected(i, "a name");
        };
        if is_reserved(word) {
            if self.speculative.get() > 0 {
                return self.expected(i, "a name");
            }
            let start = self.offset(i);
            return self.refuse(
                ErrorCode::Reserved,
                start,
                start + word.len(),
                format!("`{word}` as a name"),
                format!("`{word}` is a reserved word in a module"),
                Some("choose another name".to_string()),
            );
        }
        self.identifier_name(i)
    }

    /// A `BindingIdentifier` or a `BindingPattern`.
    pub(crate) fn binding_target(&self, i: &'a str) -> PResult<'a, BindingTarget> {
        if self.at_punct(i, "{") || self.at_punct(i, "[") {
            let (rest, pattern) = self.binding_pattern(i)?;
            return Ok((rest, pattern));
        }
        let (rest, name) = self.binding_identifier(i)?;
        Ok((rest, BindingTarget::Identifier(name)))
    }

    /// `BindingPattern : ObjectBindingPattern | ArrayBindingPattern`.
    pub(crate) fn binding_pattern(&self, i: &'a str) -> PResult<'a, BindingTarget> {
        let _guard = self.enter(i)?;
        if self.at_punct(i, "{") {
            let (rest, pattern) = self.object_binding_pattern(i)?;
            return Ok((rest, BindingTarget::Object(pattern)));
        }
        let (rest, pattern) = self.array_binding_pattern(i)?;
        Ok((rest, BindingTarget::Array(pattern)))
    }

    /// `ObjectBindingPattern : { BindingPropertyList opt , BindingRestProperty opt }`.
    pub(crate) fn object_binding_pattern(&self, i: &'a str) -> PResult<'a, ObjectBindingPattern> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "{")?;
        let mut properties = Vec::new();
        let mut rest_name = None;

        loop {
            if self.at_punct(rest, "}") {
                break;
            }
            if self.at_punct(rest, "...") {
                let (after, _) = self.punctuator(rest, "...")?;
                let (after, name) = self.binding_rest_target(after)?;
                rest_name = Some(name);
                rest = after;
                if !self.at_punct(rest, "}") {
                    return self.unexpected(rest, "`}` (the `...` rest comes last)");
                }
                break;
            }
            let (after, property) = self.binding_property(rest)?;
            properties.push(property);
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, "}") {
                return self.expected(rest, "`,` or `}`");
            }
        }

        let (rest, _) = self.punctuator(rest, "}")?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            ObjectBindingPattern {
                properties,
                rest: rest_name,
                span,
            },
        ))
    }

    /// The name after `...` in a pattern (`... BindingPattern` is removed).
    fn binding_rest_target(&self, i: &'a str) -> PResult<'a, Ident> {
        if self.at_punct(i, "{") || self.at_punct(i, "[") {
            let at = self.offset(i);
            return self.refuse(
                ErrorCode::Syntax,
                at,
                at + 1,
                "a pattern after `...`",
                "a rest element binds one name",
                Some("...rest, then destructure `rest` in its own declaration".to_string()),
            );
        }
        self.binding_identifier(i)
    }

    /// `ArrayBindingPattern : [ Elision opt BindingRestElement opt ]` and the
    /// list forms.
    pub(crate) fn array_binding_pattern(&self, i: &'a str) -> PResult<'a, ArrayBindingPattern> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "[")?;
        let mut elements = Vec::new();
        let mut rest_name = None;

        loop {
            if self.at_punct(rest, "]") {
                break;
            }
            if self.at_punct(rest, ",") {
                elements.push(None);
                (rest, _) = self.punctuator(rest, ",")?;
                continue;
            }
            if self.at_punct(rest, "...") {
                let (after, _) = self.punctuator(rest, "...")?;
                let (after, name) = self.binding_rest_target(after)?;
                rest_name = Some(name);
                rest = after;
                if !self.at_punct(rest, "]") {
                    return self.unexpected(rest, "`]` (the `...` rest comes last)");
                }
                break;
            }
            let (after, element) = self.binding_element(rest)?;
            elements.push(Some(element));
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, "]") {
                return self.expected(rest, "`,` or `]`");
            }
        }

        let (rest, _) = self.punctuator(rest, "]")?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            ArrayBindingPattern {
                elements,
                rest: rest_name,
                span,
            },
        ))
    }

    /// `BindingProperty : SingleNameBinding | LiteralPropertyName : BindingElement`
    /// (no computed key).
    pub(crate) fn binding_property(&self, i: &'a str) -> PResult<'a, BindingProperty> {
        let start = self.offset(i);
        if self.at_punct(i, "[") {
            return self.refuse(
                ErrorCode::Syntax,
                start,
                start + 1,
                "a computed key `[…]` in a destructuring pattern",
                "a destructuring key is a fixed name",
                Some("{ fixedName: value }".to_string()),
            );
        }
        let (rest, key) = self.literal_property_name(i)?;

        if self.at_punct(rest, ":") {
            let (rest, _) = self.punctuator(rest, ":")?;
            let (rest, value) = self.binding_element(rest)?;
            let span = self.span(start, self.end_of(rest));
            return Ok((rest, BindingProperty::Property { key, value, span }));
        }

        let LiteralPropertyName::Identifier(name) = key else {
            return self.expected(rest, "`:`");
        };
        if is_reserved(&name.name) {
            // Read it again as a binding name for its E-RESERVED.
            let (_, _) = self.binding_identifier(i)?;
        }
        let (rest, init) = self.optional_initializer(rest)?;
        let span = self.span(start, self.end_of(rest));
        Ok((rest, BindingProperty::Single { name, init, span }))
    }

    /// `BindingElement : SingleNameBinding | BindingPattern Initializer opt`.
    pub(crate) fn binding_element(&self, i: &'a str) -> PResult<'a, BindingElement> {
        let start = self.offset(i);
        let (rest, target) = self.binding_target(i)?;
        let (rest, init) = self.optional_initializer(rest)?;
        let span = self.span(start, self.end_of(rest));
        Ok((rest, BindingElement { target, init, span }))
    }

    /// `LiteralPropertyName : IdentifierName | StringLiteral | NumericLiteral`
    /// (G7 checked).
    pub(crate) fn literal_property_name(&self, i: &'a str) -> PResult<'a, LiteralPropertyName> {
        let start = self.offset(i);
        match i.chars().next() {
            Some('"' | '\'') => {
                let (rest, (value, end)) = self.string_literal(i)?;
                self.check_property_name(
                    &value.to_string_lossy(),
                    start,
                    end,
                    &format!("`{}`", self.text(start, end)),
                )?;
                let span = self.span(start, end);
                Ok((rest, LiteralPropertyName::String { value, span }))
            }
            Some(ch) if ch.is_ascii_digit() || ch == '.' => {
                let (rest, (value, end)) = self.numeric_literal(i)?;
                Ok((
                    rest,
                    LiteralPropertyName::Number {
                        value,
                        span: self.span(start, end),
                    },
                ))
            }
            _ => {
                let (rest, name) = self.identifier_name(i)?;
                self.check_property_name(
                    &name.name,
                    name.span.start,
                    name.span.end,
                    &format!("`{}`", name.name),
                )?;
                Ok((rest, LiteralPropertyName::Identifier(name)))
            }
        }
    }

    /// `Initializer : = AssignmentExpression`.
    pub(crate) fn initializer(&self, i: &'a str) -> PResult<'a, Expression> {
        let (rest, _) = self.punctuator(i, "=")?;
        cut(self.assignment_expression(rest))
    }

    /// `Initializer opt`.
    pub(crate) fn optional_initializer(&self, i: &'a str) -> PResult<'a, Option<Expression>> {
        if !self.at_punct(i, "=") {
            return Ok((i, None));
        }
        let (rest, init) = self.initializer(i)?;
        Ok((rest, Some(init)))
    }

    /// `FormalParameters : [empty] | FormalParameterList ,opt` (no rest
    /// parameter: E-REST). Stops before `)`.
    pub(crate) fn formal_parameters(&self, i: &'a str) -> PResult<'a, Vec<FormalParameter>> {
        let mut rest = i;
        let mut params = Vec::new();
        loop {
            if self.at_punct(rest, ")") {
                break;
            }
            if self.at_punct(rest, "...") {
                let at = self.offset(rest);
                return self.removed(
                    ErrorCode::Rest,
                    at,
                    at + 3,
                    "a rest parameter `...`",
                    "take an array parameter: `(items: string[]) => …`",
                );
            }
            let (after, param) = self.formal_parameter(rest)?;
            params.push(param);
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, ")") {
                return self.expected(rest, "`,` or `)`");
            }
        }
        Ok((rest, params))
    }

    /// `FormalParameter : BindingIdentifier ? opt TypeAnnotation opt
    /// Initializer opt | BindingPattern TypeAnnotation opt`.
    pub(crate) fn formal_parameter(&self, i: &'a str) -> PResult<'a, FormalParameter> {
        let start = self.offset(i);
        let (rest, target) = self.binding_target(i)?;
        let is_pattern = !matches!(target, BindingTarget::Identifier(_));

        let (rest, optional) = if !is_pattern && self.at_punct(rest, "?") {
            let (rest, _) = self.punctuator(rest, "?")?;
            (rest, true)
        } else {
            (rest, false)
        };
        let (rest, type_annotation) = if self.at_punct(rest, ":") {
            let (rest, ty) = self.type_annotation(rest)?;
            (rest, Some(ty))
        } else {
            (rest, None)
        };
        if is_pattern && self.at_punct(rest, "=") {
            let at = self.offset(rest);
            return self.refuse(
                ErrorCode::Syntax,
                at,
                at + 1,
                "a default value for a destructured parameter",
                "a pattern parameter cannot have a default",
                Some("take the object as a parameter and destructure it in the body".to_string()),
            );
        }
        let (rest, init) = self.optional_initializer(rest)?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            FormalParameter {
                target,
                optional,
                type_annotation,
                init,
                span,
            },
        ))
    }
}
