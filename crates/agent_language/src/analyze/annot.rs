//! K-ANNOT: the kind a type annotation stands for.

use std::collections::BTreeMap;

use super::Analyzer;
use crate::ast::{LiteralPropertyName, PredefinedType, Type, TypeKind};
use crate::diagnostic::ErrorCode;
use crate::kinds::Kind;

impl Analyzer<'_> {
    /// K-ANNOT: ⟦T⟧. A union whose join does not exist is E-MIXED; the
    /// annotation then counts as `None` (already reported).
    pub(super) fn annotation(&mut self, annotation: &Type) -> Option<Kind> {
        match &annotation.kind {
            TypeKind::Paren(inner) => self.annotation(inner),
            TypeKind::Predefined(PredefinedType::Null | PredefinedType::Undefined | PredefinedType::Void) => {
                Some(Kind::Nil)
            }
            // any, unknown, number, boolean, string, never, object: data.
            TypeKind::Predefined(_) | TypeKind::Literal(_) => Some(Kind::Data),
            TypeKind::Array(element) => Some(Kind::list(self.annotation(element)?)),
            TypeKind::Tuple(positions) => {
                let mut kinds = Vec::with_capacity(positions.len());
                for position in positions {
                    kinds.push(self.annotation(position)?);
                }
                Some(Kind::tuple(kinds))
            }
            TypeKind::Object(properties) => {
                let mut fields = BTreeMap::new();
                for property in properties {
                    let kind = self.annotation(&property.type_annotation)?;
                    fields.insert(property_name(&property.name), kind);
                }
                Some(Kind::record(fields))
            }
            TypeKind::Union(members) => {
                let mut joined: Option<Kind> = None;
                for member in members {
                    let kind = self.annotation(member)?;
                    joined = match joined {
                        None => Some(kind),
                        Some(previous) => match previous.join(&kind) {
                            Some(join) => Some(join),
                            None => {
                                self.mixed_annotation(annotation, &previous, &kind);
                                return None;
                            }
                        },
                    };
                }
                joined
            }
            TypeKind::Reference { name, arguments } => self.reference(&name.name, arguments),
        }
    }

    fn reference(&mut self, name: &str, arguments: &[Type]) -> Option<Kind> {
        let first = arguments.first();

        let kind = match (name, first) {
            ("Array" | "ReadonlyArray", Some(element)) => Kind::list(self.annotation(element)?),
            ("Promise", Some(inner)) => Kind::promise(self.annotation(inner)?),
            ("AsyncIterable" | "AsyncGenerator", Some(inner)) => {
                Kind::stream(self.annotation(inner)?)
            }
            // `Record<…>`, `Map<…>`, `Date` and every name the table does not
            // define are data; an SDK class means exactly that class.
            _ => self.table.type_kind(name).cloned().unwrap_or(Kind::Data),
        };

        Some(kind)
    }

    fn mixed_annotation(&mut self, annotation: &Type, left: &Kind, right: &Kind) {
        let found = format!(
            "`{}`, a union of {} and {}",
            self.text(annotation.span),
            super::messages::describe(left),
            super::messages::describe(right)
        );
        self.error(
            ErrorCode::Mixed,
            annotation.span,
            found,
            "a value is an SDK object or plain data, never either; a union of SDK classes is fine",
            Some("use `| null` for \"nothing\" (`Task | null`), or two variables".to_string()),
        );
    }
}

/// A property name as a record field name.
pub(super) fn property_name(name: &LiteralPropertyName) -> String {
    match name {
        LiteralPropertyName::Identifier(ident) => ident.name.clone(),
        LiteralPropertyName::String { value, .. } => value.to_string_lossy(),
        LiteralPropertyName::Number { value, .. } => number_key(*value),
    }
}

/// A numeric property name as JavaScript spells it as a key (`1`, `1.5`).
pub(super) fn number_key(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}
