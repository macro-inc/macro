//! The SDK kind table (section 5 of the spec): its JSON format, the loader's
//! checks, and `lookup(receiver, member)` for the analyzer.
//!
//! The JSON types (`TableJson` and below) mirror the format of section 5.1
//! and are private to this module, so `sdk_catalog`'s types (`KindTableData`,
//! whose names `Call`, `Prop`, `Member`, `Lookup` and `KindTableError` match
//! these) can later replace them without touching the analyzer. The analyzer
//! sees only [`KindTable`], whose kinds are already resolved into [`Kind`]s.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::kinds::{Kind, Receiver};

/// The names `main`'s parameter may hold besides `module` (K-CTX).
const CONTEXT_NAMES: [&str; 3] = ["macro", "session", "execution"];

/// The property names G7 bans everywhere.
pub const BANNED_NAMES: [&str; 7] = [
    "constructor",
    "prototype",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// The string-keyed properties of `Object.prototype`, which T1 keeps out of
/// every receiver's usable members.
const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

/// The table format version this loader reads.
const TABLE_VERSION: u32 = 1;

// ---------------------------------------------------------------------------
// The JSON format of section 5.1.

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct TableJson {
    version: u32,
    sdk: String,
    context: BTreeMap<String, KindJson>,
    receivers: BTreeMap<String, ReceiverJson>,
    types: BTreeMap<String, KindJson>,
    images: Vec<String>,
    error_fields: Vec<String>,
    /// Permission entities, for settings screens; the analyzer ignores them.
    #[serde(default, rename = "entities")]
    _entities: serde::de::IgnoredAny,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReceiverJson {
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    extends: Option<String>,
    /// The permission entity, for settings screens; the analyzer ignores it.
    #[serde(default, rename = "entity")]
    _entity: serde::de::IgnoredAny,
    members: BTreeMap<String, MemberJson>,
}

/// `"hidden"`, `{ "prop": … }` or `{ "call": … }`.
#[derive(Deserialize)]
#[serde(untagged)]
enum MemberJson {
    Hidden(HiddenJson),
    Usable(UsableJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum HiddenJson {
    Hidden,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
enum UsableJson {
    Prop(PropJson),
    Call(CallJson),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PropJson {
    kind: KindJson,
    #[serde(default)]
    request: bool,
    #[serde(default)]
    hint: Option<Hint>,
    #[serde(default, rename = "summary")]
    _summary: serde::de::IgnoredAny,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CallJson {
    returns: KindJson,
    request: bool,
    #[serde(default)]
    hint: Option<Hint>,
    #[serde(default)]
    lazy: bool,
    #[serde(default)]
    declared_in: Option<String>,
    #[serde(default, rename = "summary")]
    _summary: serde::de::IgnoredAny,
}

/// `"data"`, `"opaque"`, or an object with exactly one key.
#[derive(Deserialize)]
#[serde(untagged)]
enum KindJson {
    Named(NamedKindJson),
    Built(BuiltKindJson),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum NamedKindJson {
    Data,
    Opaque,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
enum BuiltKindJson {
    Object(Vec<String>),
    List(Box<KindJson>),
    Tuple(Vec<KindJson>),
    Record(BTreeMap<String, KindJson>),
    Shape(String),
    Promise(Box<KindJson>),
    Stream(Box<KindJson>),
    OneOf(Vec<KindJson>),
}

// ---------------------------------------------------------------------------
// The loaded table.

/// The hint class of a request-making member, from its `@readonly`, `@write`,
/// `@send` or `@destructive` tag.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Deserialize,
    serde::Serialize,
    strum::Display,
    strum::AsRefStr,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Hint {
    /// Reads.
    Read,
    /// Writes.
    Write,
    /// Sends something to someone.
    Send,
    /// Deletes or takes away access.
    Delete,
}

/// A method, or a property holding a function (a lazy field).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// What calling it returns.
    pub returns: Kind,
    /// Whether calling it can make a request.
    pub request: bool,
    /// The hint class; present whenever `request` is.
    pub hint: Option<Hint>,
    /// A property holding a function, such as `Document.name`.
    pub lazy: bool,
    /// The class that declares it, when the receiver inherits it.
    pub declared_in: Option<String>,
}

/// A property or getter read without a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prop {
    /// What reading it gives.
    pub kind: Kind,
    /// Whether reading it can make a request (a getter returning a promise).
    pub request: bool,
    /// The hint class; present whenever `request` is.
    pub hint: Option<Hint>,
}

/// One member of a receiver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Member {
    /// A method or lazy field.
    Call(Call),
    /// A property or getter.
    Prop(Prop),
    /// Exists at run time and must not be used.
    Hidden,
}

/// The answer to `lookup(C, m)` (section 3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup<'table> {
    /// A method or lazy field.
    Call(&'table Call),
    /// A property or getter.
    Prop(&'table Prop),
    /// Exists and must not be used.
    Hidden,
    /// An instance has no such property (or only `Object.prototype`'s).
    Absent,
}

/// Something SDK members hang off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverEntry {
    /// For a class receiver, the SDK class.
    pub class: Option<String>,
    /// For a class receiver, the class it extends.
    pub extends: Option<String>,
    /// Every member an instance has, inherited ones included.
    pub members: BTreeMap<String, Member>,
}

/// Something the loader accepted but changed: a `oneOf` with no join became `Opaque`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableWarning {
    /// Where in the table, e.g. `receivers.search.members.all`.
    pub at: String,
    /// What happened.
    pub message: String,
}

/// Why a table was refused (section 5.1's loader checks, and malformed JSON).
#[derive(Debug, thiserror::Error)]
pub enum KindTableError {
    /// The text is not a table in the format of section 5.1.
    #[error("the kind table is not valid JSON of its format: {0}")]
    Format(#[from] serde_json::Error),
    /// A version this loader does not read.
    #[error("the kind table has version {0}; this loader reads version 1")]
    Version(u32),
    /// A kind names a receiver that has no entry.
    #[error("{at} names the receiver `{receiver}`, which has no entry")]
    UnknownReceiver {
        /// The receiver named.
        receiver: String,
        /// Where.
        at: String,
    },
    /// An `object` kind with no receivers.
    #[error("{at} is an object kind with no receivers")]
    EmptyReceivers {
        /// Where.
        at: String,
    },
    /// A usable member named `then`, a G7 name or an `Object.prototype` property (T1).
    #[error("`{receiver}.{member}` is usable, but that name must be hidden or absent")]
    ReservedName {
        /// The receiver.
        receiver: String,
        /// The member.
        member: String,
    },
    /// A request-making member without a hint.
    #[error("`{receiver}.{member}` makes a request but has no hint")]
    MissingHint {
        /// The receiver.
        receiver: String,
        /// The member.
        member: String,
    },
    /// `images` names a receiver whose `toJSON` is not hidden.
    #[error("`images` names `{receiver}`, which has no hidden `toJSON`")]
    ImageWithoutToJson {
        /// The receiver.
        receiver: String,
    },
    /// A `shape` reference to a name not in `types`.
    #[error("{at} refers to the shape `{shape}`, which `types` does not define")]
    UnknownShape {
        /// The shape named.
        shape: String,
        /// Where.
        at: String,
    },
    /// A shape that refers to itself.
    #[error("the shape `{shape}` refers to itself")]
    RecursiveShape {
        /// The shape.
        shape: String,
    },
    /// A context name other than `macro`, `session` and `execution`.
    #[error("`context` names `{name}`; only macro, session and execution are allowed")]
    UnknownContext {
        /// The name.
        name: String,
    },
}

/// The SDK kind table, loaded and checked.
#[derive(Clone, Debug)]
pub struct KindTable {
    sdk: String,
    context: BTreeMap<String, Kind>,
    receivers: BTreeMap<Receiver, ReceiverEntry>,
    types: BTreeMap<String, Kind>,
    images: BTreeSet<Receiver>,
    error_fields: Vec<String>,
    warnings: Vec<TableWarning>,
}

impl KindTable {
    /// Load a table from its JSON text, applying every check of section 5.1.
    pub fn from_json(text: &str) -> Result<KindTable, KindTableError> {
        let json: TableJson = serde_json::from_str(text)?;
        let TableJson {
            version,
            sdk,
            context,
            receivers,
            types,
            images,
            error_fields,
            _entities: _,
        } = json;

        if version != TABLE_VERSION {
            return Err(KindTableError::Version(version));
        }

        let mut resolver = Resolver {
            shapes: &types,
            receivers: &receivers,
            resolved_shapes: HashMap::new(),
            resolving: Vec::new(),
            warnings: Vec::new(),
        };

        let mut loaded_context = BTreeMap::new();
        for (name, kind) in &context {
            if !CONTEXT_NAMES.contains(&name.as_str()) {
                return Err(KindTableError::UnknownContext { name: name.clone() });
            }

            let kind = resolver.resolve(kind, &format!("context.{name}"))?;
            loaded_context.insert(name.clone(), kind);
        }

        let mut loaded_types = BTreeMap::new();
        for name in types.keys() {
            let kind = resolver.shape(name, &format!("types.{name}"))?;
            loaded_types.insert(name.clone(), kind);
        }

        let mut loaded_receivers = BTreeMap::new();
        for (name, receiver) in &receivers {
            let entry = resolver.receiver(name, receiver)?;
            loaded_receivers.insert(Receiver::from(name.as_str()), entry);
        }

        let mut loaded_images = BTreeSet::new();
        for name in &images {
            let has_hidden_to_json = loaded_receivers
                .get(name.as_str())
                .and_then(|entry: &ReceiverEntry| entry.members.get("toJSON"))
                .is_some_and(|member| *member == Member::Hidden);

            if !has_hidden_to_json {
                return Err(KindTableError::ImageWithoutToJson {
                    receiver: name.clone(),
                });
            }

            loaded_images.insert(Receiver::from(name.as_str()));
        }

        Ok(KindTable {
            sdk,
            context: loaded_context,
            receivers: loaded_receivers,
            types: loaded_types,
            images: loaded_images,
            error_fields: {
                let mut unique: Vec<String> = Vec::new();
                for field in error_fields {
                    if !unique.contains(&field) {
                        unique.push(field);
                    }
                }
                unique
            },
            warnings: resolver.warnings,
        })
    }

    /// `lookup(C, m)` of section 3.2.
    pub fn lookup(&self, receiver: &str, member: &str) -> Lookup<'_> {
        let found = self
            .receivers
            .get(receiver)
            .and_then(|entry| entry.members.get(member));

        match found {
            Some(Member::Call(call)) => Lookup::Call(call),
            Some(Member::Prop(prop)) => Lookup::Prop(prop),
            Some(Member::Hidden) => Lookup::Hidden,
            None => Lookup::Absent,
        }
    }

    /// A receiver's entry.
    pub fn receiver(&self, name: &str) -> Option<&ReceiverEntry> {
        self.receivers.get(name)
    }

    /// Every receiver, by name.
    pub fn receivers(&self) -> impl Iterator<Item = (&Receiver, &ReceiverEntry)> {
        self.receivers.iter()
    }

    /// What a name of `main`'s parameter holds (`macro`, `session`, `execution`).
    pub fn context(&self, name: &str) -> Option<&Kind> {
        self.context.get(name)
    }

    /// The kind a type name in an annotation stands for (K-ANNOT).
    pub fn type_kind(&self, name: &str) -> Option<&Kind> {
        self.types.get(name)
    }

    /// Whether instances of the receiver may be returned in `images` (K-RESULT).
    pub fn is_image(&self, receiver: &str) -> bool {
        self.images.contains(receiver)
    }

    /// The extra fields readable on a caught error, in the table's order.
    pub fn error_fields(&self) -> &[String] {
        &self.error_fields
    }

    /// The SDK fingerprint the table was generated from.
    pub fn sdk(&self) -> &str {
        &self.sdk
    }

    /// What the loader changed while loading (each `oneOf` it made `Opaque`).
    pub fn warnings(&self) -> &[TableWarning] {
        &self.warnings
    }
}

/// Turns JSON kinds into [`Kind`]s, resolving shapes once each and joining
/// `oneOf`s, and checks every receiver it meets.
struct Resolver<'json> {
    shapes: &'json BTreeMap<String, KindJson>,
    receivers: &'json BTreeMap<String, ReceiverJson>,
    resolved_shapes: HashMap<String, Kind>,
    /// The shapes being resolved, to refuse a shape that refers to itself.
    resolving: Vec<String>,
    warnings: Vec<TableWarning>,
}

impl Resolver<'_> {
    fn receiver(
        &mut self,
        name: &str,
        receiver: &ReceiverJson,
    ) -> Result<ReceiverEntry, KindTableError> {
        let mut members = BTreeMap::new();

        for (member, json) in &receiver.members {
            let at = format!("receivers.{name}.members.{member}");

            let loaded = match json {
                MemberJson::Hidden(HiddenJson::Hidden) => Member::Hidden,
                MemberJson::Usable(usable) => {
                    if is_reserved_member_name(member) {
                        return Err(KindTableError::ReservedName {
                            receiver: name.to_string(),
                            member: member.clone(),
                        });
                    }

                    self.usable(name, member, usable, &at)?
                }
            };

            members.insert(member.clone(), loaded);
        }

        Ok(ReceiverEntry {
            class: receiver.class.clone(),
            extends: receiver.extends.clone(),
            members,
        })
    }

    fn usable(
        &mut self,
        receiver: &str,
        member: &str,
        usable: &UsableJson,
        at: &str,
    ) -> Result<Member, KindTableError> {
        let (request, hint) = match usable {
            UsableJson::Prop(prop) => (prop.request, prop.hint),
            UsableJson::Call(call) => (call.request, call.hint),
        };

        if request && hint.is_none() {
            return Err(KindTableError::MissingHint {
                receiver: receiver.to_string(),
                member: member.to_string(),
            });
        }

        let loaded = match usable {
            UsableJson::Prop(prop) => Member::Prop(Prop {
                kind: self.resolve(&prop.kind, at)?,
                request: prop.request,
                hint: prop.hint,
            }),
            UsableJson::Call(call) => Member::Call(Call {
                returns: self.resolve(&call.returns, at)?,
                request: call.request,
                hint: call.hint,
                lazy: call.lazy,
                declared_in: call.declared_in.clone(),
            }),
        };

        Ok(loaded)
    }

    fn shape(&mut self, name: &str, at: &str) -> Result<Kind, KindTableError> {
        if let Some(kind) = self.resolved_shapes.get(name) {
            return Ok(kind.clone());
        }

        if self.resolving.iter().any(|open| open == name) {
            return Err(KindTableError::RecursiveShape {
                shape: name.to_string(),
            });
        }

        let Some(json) = self.shapes.get(name) else {
            return Err(KindTableError::UnknownShape {
                shape: name.to_string(),
                at: at.to_string(),
            });
        };

        self.resolving.push(name.to_string());
        let kind = self.resolve(json, &format!("types.{name}"));
        self.resolving.pop();

        let kind = kind?;
        self.resolved_shapes.insert(name.to_string(), kind.clone());
        Ok(kind)
    }

    fn resolve(&mut self, json: &KindJson, at: &str) -> Result<Kind, KindTableError> {
        let built = match json {
            KindJson::Named(NamedKindJson::Data) => return Ok(Kind::Data),
            KindJson::Named(NamedKindJson::Opaque) => return Ok(Kind::Opaque),
            KindJson::Built(built) => built,
        };

        let kind = match built {
            BuiltKindJson::Object(names) => {
                for receiver in names {
                    if !self.receivers.contains_key(receiver) {
                        return Err(KindTableError::UnknownReceiver {
                            receiver: receiver.clone(),
                            at: at.to_string(),
                        });
                    }
                }

                let receivers = names.iter().map(|name| Receiver::from(name.as_str()));
                let Some(kind) = Kind::obj(receivers) else {
                    return Err(KindTableError::EmptyReceivers { at: at.to_string() });
                };
                kind
            }
            BuiltKindJson::List(element) => Kind::list(self.resolve(element, at)?),
            BuiltKindJson::Tuple(positions) => {
                let mut kinds = Vec::with_capacity(positions.len());
                for position in positions {
                    kinds.push(self.resolve(position, at)?);
                }
                Kind::tuple(kinds)
            }
            BuiltKindJson::Record(fields) => {
                let mut kinds = BTreeMap::new();
                for (field, kind) in fields {
                    kinds.insert(field.clone(), self.resolve(kind, at)?);
                }
                Kind::record(kinds)
            }
            BuiltKindJson::Shape(name) => self.shape(name, at)?,
            BuiltKindJson::Promise(inner) => Kind::promise(self.resolve(inner, at)?),
            BuiltKindJson::Stream(inner) => Kind::stream(self.resolve(inner, at)?),
            BuiltKindJson::OneOf(variants) => {
                let mut kinds = Vec::with_capacity(variants.len());
                for variant in variants {
                    kinds.push(self.resolve(variant, at)?);
                }
                self.one_of(kinds, at)
            }
        };

        Ok(kind)
    }

    /// The loader's join of a `oneOf`, or `Opaque` with a warning.
    fn one_of(&mut self, variants: Vec<Kind>, at: &str) -> Kind {
        let mut variants = variants.into_iter();
        let Some(first) = variants.next() else {
            self.warnings.push(TableWarning {
                at: at.to_string(),
                message: "an empty `oneOf` was made opaque".to_string(),
            });
            return Kind::Opaque;
        };

        let mut joined = first;
        for variant in variants {
            match structural_join(&joined, &variant) {
                Some(kind) => joined = kind,
                None => {
                    self.warnings.push(TableWarning {
                        at: at.to_string(),
                        message: format!(
                            "`oneOf` of {joined} and {variant} has no join; made opaque"
                        ),
                    });
                    return Kind::Opaque;
                }
            }
        }

        joined
    }
}

/// Whether a member with this name must not be usable (T1, T5): `then`, a G7
/// name, an `Object.prototype` property, or `toJSON` (as `sdk_catalog` checks).
fn is_reserved_member_name(name: &str) -> bool {
    matches!(name, "then" | "toJSON")
        || BANNED_NAMES.contains(&name)
        || OBJECT_PROTOTYPE_NAMES.contains(&name)
}

/// The loader's join of two variants of a value the SDK has just produced:
/// field by field and element by element (5.1). Unlike the analyzer's join,
/// containers are covariant here, which is sound because no program holds
/// the value yet. A field missing from one variant is nullish there, which
/// every kind admits.
fn structural_join(left: &Kind, right: &Kind) -> Option<Kind> {
    if let Some(kind) = left.join(right) {
        return Some(kind);
    }

    match (left, right) {
        (Kind::List(left), Kind::List(right)) => structural_join(left, right).map(Kind::list),
        (Kind::Stream(left), Kind::Stream(right)) => structural_join(left, right).map(Kind::stream),
        (Kind::Promise(left), Kind::Promise(right)) => {
            structural_join(left, right).map(Kind::promise)
        }
        (Kind::Tuple(left), Kind::Tuple(right)) if left.len() == right.len() => {
            let mut positions = Vec::with_capacity(left.len());
            for (left, right) in left.iter().zip(right.iter()) {
                positions.push(structural_join(left, right)?);
            }
            Some(Kind::tuple(positions))
        }
        (Kind::Record(left), Kind::Record(right)) => {
            let mut fields = left.as_ref().clone();
            for (name, kind) in right.iter() {
                let joined = match fields.get(name) {
                    Some(existing) => structural_join(existing, kind)?,
                    None => kind.clone(),
                };
                fields.insert(name.clone(), joined);
            }
            Some(Kind::record(fields))
        }
        _ => None,
    }
}

#[cfg(test)]
mod test;
