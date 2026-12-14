//! The SDK kind table (section 5 of the spec). The one table type and its
//! loader are `sdk_catalog`'s [`KindTable`], which applies every check of
//! section 5.1; this module is the analyzer's view of it: `lookup(C, m)`
//! (section 3.2) with the table's kinds resolved into the analyzer's
//! [`Kind`]s (shapes followed, each `oneOf` joined or read as `Opaque`).

use std::collections::HashMap;

pub use sdk_catalog::{Hint, KindTable, KindTableError, KindTableWarning, Lookup};

use crate::kinds::Kind;

/// A method, or a property holding a function, as the analyzer reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Call {
    /// What calling it returns.
    pub returns: Kind,
    /// Whether calling it can make a request.
    pub request: bool,
    /// The hint class; present whenever `request` is.
    pub hint: Option<Hint>,
    /// The class that declares it, when the receiver inherits it.
    pub declared_in: Option<String>,
}

/// A property or getter read without a call, as the analyzer reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prop {
    /// What reading it gives.
    pub kind: Kind,
    /// Whether reading it can make a request (a getter returning a promise).
    pub request: bool,
    /// The hint class; present whenever `request` is.
    pub hint: Option<Hint>,
}

/// The answer to `lookup(C, m)` (section 3.2), kinds resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Member {
    Call(Call),
    Prop(Prop),
    Hidden,
    Absent,
}

/// The analyzer's view of one table during one analysis: lookups with
/// resolved kinds, each member and shape resolved once.
pub(crate) struct TableView<'t> {
    table: &'t KindTable,
    members: HashMap<(String, String), Member>,
    shapes: HashMap<String, Kind>,
}

impl<'t> TableView<'t> {
    pub fn new(table: &'t KindTable) -> Self {
        TableView {
            table,
            members: HashMap::new(),
            shapes: HashMap::new(),
        }
    }

    /// `lookup(C, m)` of section 3.2.
    pub fn lookup(&mut self, receiver: &str, member: &str) -> Member {
        let key = (receiver.to_string(), member.to_string());
        if let Some(found) = self.members.get(&key) {
            return found.clone();
        }

        let resolved = match self.table.lookup(receiver, member) {
            Lookup::Call(call) => Member::Call(Call {
                returns: self.resolve(&call.returns),
                request: call.request,
                hint: call.hint,
                declared_in: call.declared_in.clone(),
            }),
            Lookup::Prop(prop) => Member::Prop(Prop {
                kind: self.resolve(&prop.kind),
                request: prop.request,
                hint: prop.hint,
            }),
            Lookup::Hidden => Member::Hidden,
            Lookup::Absent => Member::Absent,
        };

        self.members.insert(key, resolved.clone());
        resolved
    }

    /// What a name of `main`'s parameter holds (`macro`, `session`, `execution`).
    pub fn context(&mut self, name: &str) -> Option<Kind> {
        let kind = self.table.data().context.get(name)?;
        Some(self.resolve(kind))
    }

    /// The kind a type name in an annotation stands for (K-ANNOT).
    pub fn type_kind(&mut self, name: &str) -> Option<Kind> {
        self.table
            .data()
            .types
            .contains_key(name)
            .then(|| self.shape(name))
    }

    /// Whether instances of the receiver may be returned in `images` (K-RESULT).
    pub fn is_image(&self, receiver: &str) -> bool {
        self.table
            .data()
            .images
            .iter()
            .any(|image| image == receiver)
    }

    /// The extra fields readable on a caught error, in the table's order.
    pub fn error_fields(&self) -> &'t [String] {
        &self.table.data().error_fields
    }

    /// The SDK classes with a usable method named `name`, in name order,
    /// for messages.
    pub fn classes_with_method(&self, name: &str) -> Vec<&'t str> {
        self.table
            .data()
            .receivers
            .iter()
            .filter(|(receiver, entry)| {
                entry.class.as_deref() == Some(receiver.as_str())
                    && matches!(entry.members.get(name), Some(sdk_catalog::Member::Call(_)))
            })
            .map(|(receiver, _)| receiver.as_str())
            .collect()
    }

    /// The usable members of a receiver, by name, for messages.
    pub fn usable_members(&self, receiver: &str) -> Vec<&'t str> {
        self.table
            .receiver(receiver)
            .map(|entry| {
                entry
                    .members
                    .iter()
                    .filter(|(_, member)| **member != sdk_catalog::Member::Hidden)
                    .map(|(name, _)| name.as_str())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A named shape, resolved once.
    fn shape(&mut self, name: &str) -> Kind {
        if let Some(kind) = self.shapes.get(name) {
            return kind.clone();
        }

        // The loader refuses recursive and missing shapes; `Opaque` is the
        // reading that can never let a value through if that ever changed.
        let kind = match self.table.data().types.get(name) {
            Some(definition) => self.resolve(definition),
            None => Kind::Opaque,
        };
        self.shapes.insert(name.to_string(), kind.clone());
        kind
    }

    /// A table kind as an analyzer kind.
    fn resolve(&mut self, kind: &sdk_catalog::Kind) -> Kind {
        use sdk_catalog::Kind as Table;

        match kind {
            Table::Data => Kind::Data,
            Table::Opaque => Kind::Opaque,
            Table::Object(receivers) => {
                Kind::obj(receivers.iter().map(String::as_str)).unwrap_or(Kind::Opaque)
            }
            Table::List(item) => Kind::list(self.resolve(item)),
            Table::Tuple(items) => {
                let items = items.iter().map(|item| self.resolve(item)).collect();
                Kind::tuple(items)
            }
            Table::Record(fields) => {
                let fields = fields
                    .iter()
                    .map(|(name, item)| (name.clone(), self.resolve(item)))
                    .collect();
                Kind::record(fields)
            }
            Table::Shape(name) => self.shape(name),
            Table::Promise(item) => Kind::promise(self.resolve(item)),
            Table::Stream(item) => Kind::stream(self.resolve(item)),
            // The loader's join of the variants, `Opaque` where they conflict (5.1).
            Table::OneOf(variants) => {
                let joined = self.table.join_one_of(variants);
                self.resolve(&joined)
            }
        }
    }
}

#[cfg(test)]
mod test;
