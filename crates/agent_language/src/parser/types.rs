//! 2.5 Types: kept in the tree for the analyzer (K-ANNOT), erased at run time.

use super::lexical::is_reserved;
use super::{PResult, Parser, cut};
use crate::ast::{LiteralType, PredefinedType, PropertySignature, Type, TypeKind};
use crate::diagnostic::ErrorCode;

/// `PredefinedType`.
fn predefined(word: &str) -> Option<PredefinedType> {
    Some(match word {
        "any" => PredefinedType::Any,
        "unknown" => PredefinedType::Unknown,
        "number" => PredefinedType::Number,
        "boolean" => PredefinedType::Boolean,
        "string" => PredefinedType::String,
        "void" => PredefinedType::Void,
        "null" => PredefinedType::Null,
        "undefined" => PredefinedType::Undefined,
        "never" => PredefinedType::Never,
        "object" => PredefinedType::Object,
        _ => return None,
    })
}

/// Type operators and forms TypeScript has and 2.5 removes, by first word.
const REMOVED_TYPE_WORDS: &[&str] = &[
    "typeof", "keyof", "readonly", "infer", "unique", "new", "asserts", "this", "abstract",
];

impl<'a> Parser<'a> {
    /// `TypeAnnotation : : Type`.
    pub(crate) fn type_annotation(&self, i: &'a str) -> PResult<'a, Type> {
        let (rest, _) = self.punctuator(i, ":")?;
        cut(self.union_type(rest))
    }

    /// A type node from `start` to the end of the last token before `i`.
    fn type_node(&self, kind: TypeKind, start: usize, i: &'a str) -> Type {
        Type {
            kind,
            span: self.span(start, self.end_of(i)),
        }
    }

    /// E-SYNTAX for a TypeScript type form that 2.5 removes.
    fn removed_type<T>(&self, start: usize, end: usize, found: String) -> PResult<'a, T> {
        self.refuse(
            ErrorCode::Syntax,
            start,
            end,
            found,
            "types here say \"this is a Task\", \"a list of Tasks\" or \"plain data\"; other type forms are not part of this language",
            Some("use a class name, `T[]`, `Array<T>`, a union `A | B`, `{ field: T }`, a tuple `[A, B]`, a literal, or `string`, `number`, `boolean`, `unknown`".to_string()),
        )
    }

    /// `Type : UnionType` and `UnionType : PrimaryType | UnionType | PrimaryType`
    /// (no leading `|`).
    pub(crate) fn union_type(&self, i: &'a str) -> PResult<'a, Type> {
        let _guard = self.enter(i)?;
        let start = self.offset(i);
        if self.at_punct(i, "|") {
            return self.removed_type(start, start + 1, "a leading `|` in a type".to_string());
        }
        let (mut rest, first) = self.primary_type(i)?;
        let mut members = vec![first];
        while self.at_punct(rest, "|") {
            let (after, _) = self.punctuator(rest, "|")?;
            let (after, member) = cut(self.primary_type(after))?;
            members.push(member);
            rest = after;
            self.check_chain(rest, 0)?;
        }
        if self.at_punct(rest, "&") {
            let at = self.offset(rest);
            return self.removed_type(at, at + 1, "an intersection type `&`".to_string());
        }
        if members.len() == 1
            && let Some(only) = members.pop()
        {
            return Ok((rest, only));
        }
        Ok((rest, self.type_node(TypeKind::Union(members), start, rest)))
    }

    /// `PrimaryType`, with `ArrayType : PrimaryType [no LineTerminator here] [ ]`.
    pub(crate) fn primary_type(&self, i: &'a str) -> PResult<'a, Type> {
        let start = self.offset(i);
        let (mut rest, mut ty) = self.primary_type_base(i)?;
        let mut links = 0;
        while self.at_punct(rest, "[") && !self.newline_before(self.offset(rest)) {
            let (after, _) = self.punctuator(rest, "[")?;
            if !self.at_punct(after, "]") {
                let at = self.offset(rest);
                return self.removed_type(
                    at,
                    self.offset(after) + 1,
                    "an indexed access type `T[K]`".to_string(),
                );
            }
            let (after, _) = self.punctuator(after, "]")?;
            ty = self.type_node(TypeKind::Array(Box::new(ty)), start, after);
            rest = after;
            links += 1;
            self.check_chain(rest, links)?;
        }
        Ok((rest, ty))
    }

    /// The `PrimaryType` alternatives before any `[]`.
    fn primary_type_base(&self, i: &'a str) -> PResult<'a, Type> {
        let start = self.offset(i);
        match i.chars().next() {
            Some('(') => {
                // `ParenthesizedType`; `(a: T) => U` is a function type.
                let (rest, _) = self.punctuator(i, "(")?;
                let inner = self.union_type(rest);
                let (rest, inner) = match inner {
                    Ok((rest, inner)) if self.at_punct(rest, ")") => (rest, inner),
                    Err(nom::Err::Failure(error)) => return Err(nom::Err::Failure(error)),
                    _ => return self.removed_type(start, start + 1, "a function type".to_string()),
                };
                let (rest, _) = self.punctuator(rest, ")")?;
                if self.at_punct(rest, "=>") {
                    return self.removed_type(
                        start,
                        self.offset(rest) + 2,
                        "a function type".to_string(),
                    );
                }
                return Ok((
                    rest,
                    self.type_node(TypeKind::Paren(Box::new(inner)), start, rest),
                ));
            }
            Some('{') => return self.object_type(i),
            Some('[') => return self.tuple_type(i),
            Some('"' | '\'') => {
                let (rest, (value, _)) = self.string_literal(i)?;
                return Ok((
                    rest,
                    self.type_node(TypeKind::Literal(LiteralType::String(value)), start, rest),
                ));
            }
            Some('`') => {
                return self.removed_type(start, start + 1, "a template literal type".to_string());
            }
            Some('-') => {
                let (rest, _) = self.punctuator(i, "-")?;
                if !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
                    return self.expected(rest, "a number");
                }
                let (rest, (value, _)) = self.numeric_literal(rest)?;
                return Ok((
                    rest,
                    self.type_node(TypeKind::Literal(LiteralType::Number(-value)), start, rest),
                ));
            }
            Some(ch) if ch.is_ascii_digit() || ch == '.' => {
                let (rest, (value, _)) = self.numeric_literal(i)?;
                return Ok((
                    rest,
                    self.type_node(TypeKind::Literal(LiteralType::Number(value)), start, rest),
                ));
            }
            Some('<') => {
                return self.removed_type(
                    start,
                    start + 1,
                    "a generic function type `<T>(…) => …`".to_string(),
                );
            }
            _ => {}
        }

        let Some(word) = self.peek_word(i) else {
            return self.expected(i, "a type");
        };
        if let Some(predefined) = predefined(word) {
            let (rest, _) = self.identifier_name(i)?;
            return Ok((
                rest,
                self.type_node(TypeKind::Predefined(predefined), start, rest),
            ));
        }
        if word == "true" || word == "false" {
            let (rest, _) = self.identifier_name(i)?;
            return Ok((
                rest,
                self.type_node(
                    TypeKind::Literal(LiteralType::Boolean(word == "true")),
                    start,
                    rest,
                ),
            ));
        }
        if REMOVED_TYPE_WORDS.contains(&word) {
            return self.removed_type(start, start + word.len(), format!("`{word}` in a type"));
        }
        if is_reserved(word) {
            return self.expected(i, "a type");
        }

        // `TypeReference : TypeName [no LineTerminator here] TypeArguments opt`.
        let (rest, name) = self.identifier_name(i)?;
        if self.at_punct(rest, ".") {
            let end = self.offset(rest) + 1;
            return self.removed_type(
                start,
                end,
                format!("a qualified type name `{}.…`", name.name),
            );
        }
        let (rest, arguments) = if rest.starts_with('<') && !self.newline_before(self.offset(rest))
        {
            self.type_arguments(rest)?
        } else {
            (rest, Vec::new())
        };
        Ok((
            rest,
            self.type_node(TypeKind::Reference { name, arguments }, start, rest),
        ))
    }

    /// `TypeArguments : < TypeArgumentList >`, matching single `<` and `>`.
    pub(crate) fn type_arguments(&self, i: &'a str) -> PResult<'a, Vec<Type>> {
        let (mut rest, _) = self.type_angle(i, '<')?;
        let mut arguments = Vec::new();
        loop {
            let (after, argument) = self.union_type(rest)?;
            arguments.push(argument);
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
                continue;
            }
            break;
        }
        let (rest, _) = self.type_angle(rest, '>')?;
        Ok((rest, arguments))
    }

    /// `ObjectType : { TypeBody opt }`, members separated by `;` or `,`.
    pub(crate) fn object_type(&self, i: &'a str) -> PResult<'a, Type> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "{")?;
        let mut members = Vec::new();
        loop {
            if self.at_punct(rest, "}") {
                break;
            }
            let (after, member) = self.property_signature(rest)?;
            members.push(member);
            rest = after;
            if self.at_punct(rest, ";") || self.at_punct(rest, ",") {
                let p = if self.at_punct(rest, ";") { ";" } else { "," };
                (rest, _) = self.punctuator(rest, p)?;
            } else if !self.at_punct(rest, "}") {
                return self.expected(rest, "`;`, `,` or `}`");
            }
        }
        let (rest, _) = self.punctuator(rest, "}")?;
        Ok((rest, self.type_node(TypeKind::Object(members), start, rest)))
    }

    /// `PropertySignature : LiteralPropertyName ? opt TypeAnnotation`.
    pub(crate) fn property_signature(&self, i: &'a str) -> PResult<'a, PropertySignature> {
        let start = self.offset(i);
        if self.at_punct(i, "[") {
            return self.removed_type(
                start,
                start + 1,
                "an index signature `[key: string]: T`".to_string(),
            );
        }
        if let Some(word) = self.peek_word(i)
            && (word == "readonly" || word == "get" || word == "set")
        {
            let after = i.get(word.len()..).unwrap_or("");
            let (after, ()) = self.ws(after)?;
            if self.peek_word(after).is_some() || after.starts_with(['"', '\'', '[']) {
                return self.removed_type(
                    start,
                    start + word.len(),
                    format!("`{word}` in an object type"),
                );
            }
        }
        let (rest, name) = self.literal_property_name(i)?;
        let (rest, optional) = if self.at_punct(rest, "?") {
            let (rest, _) = self.punctuator(rest, "?")?;
            (rest, true)
        } else {
            (rest, false)
        };
        if self.at_punct(rest, "(") || rest.starts_with('<') {
            let at = self.offset(rest);
            return self.removed_type(
                start,
                at + 1,
                "a method signature in an object type".to_string(),
            );
        }
        let (rest, type_annotation) = cut(self.type_annotation(rest))?;
        let span = self.span(start, self.end_of(rest));
        Ok((
            rest,
            PropertySignature {
                name,
                optional,
                type_annotation,
                span,
            },
        ))
    }

    /// `TupleType : [ TupleElementTypes opt ]` (no optional or rest elements).
    pub(crate) fn tuple_type(&self, i: &'a str) -> PResult<'a, Type> {
        let start = self.offset(i);
        let (mut rest, _) = self.punctuator(i, "[")?;
        let mut elements = Vec::new();
        loop {
            if self.at_punct(rest, "]") {
                break;
            }
            if self.at_punct(rest, "...") {
                let at = self.offset(rest);
                return self.removed_type(at, at + 3, "a rest element in a tuple type".to_string());
            }
            let (after, element) = self.union_type(rest)?;
            if self.at_punct(after, "?") {
                let at = self.offset(after);
                return self.removed_type(
                    at,
                    at + 1,
                    "an optional element in a tuple type".to_string(),
                );
            }
            elements.push(element);
            rest = after;
            if self.at_punct(rest, ",") {
                (rest, _) = self.punctuator(rest, ",")?;
            } else if !self.at_punct(rest, "]") {
                return self.expected(rest, "`,` or `]`");
            }
        }
        let (rest, _) = self.punctuator(rest, "]")?;
        Ok((rest, self.type_node(TypeKind::Tuple(elements), start, rest)))
    }
}
