//! The SDK kind table: every receiver an agent's program can hold (`macro`,
//! the namespace `tasks`, the class `Task`, the sub-object `Task.access`) and
//! every member an instance has, with what it returns, whether it makes a
//! request and its hint class (`read`, `write`, `send`, `delete`).
//!
//! It is generated from the public SDK at build time by
//! `packages/sdk-mcp/scripts/kind-table.ts` (whose `src/kind-table.ts` is the
//! TypeScript side of these types) and embedded through `code_mode_assets`;
//! it is never committed. A member's key is `<receiver>.<member>`
//! (`tasks.create`, `Task.rename`, `Document.access.grant`): the string agent
//! permission policies are written in.
//!
//! The agent language's analyzer types programs with [`KindTable::lookup`];
//! the permission service lists what a person can allow or deny with
//! [`KindTable::catalog`].

#![deny(missing_docs)]

use std::collections::{BTreeMap, HashMap};
#[cfg(feature = "embedded")]
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// A member's hint class, from its `@readonly` / `@write` / `@send` /
/// `@destructive` tag. Permission kinds are these four.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumString,
    strum::IntoStaticStr,
    strum::EnumIter,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub enum Hint {
    /// Only reads.
    Read,
    /// Changes data in a way the user can undo.
    Write,
    /// Sends something new outside Macro, such as an email.
    Send,
    /// Deletes, overwrites or cancels: changes that can't be taken back.
    Delete,
}

/// What a value is, as far as the analyzer cares. The JSON spelling is the
/// grammar's: `"data"`, `"opaque"`, or a one-key object such as
/// `{ "object": ["Task"] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Plain values with no SDK object, function or accessor inside.
    Data,
    /// Bytes, a `Blob`, a function, or a mix of data and SDK objects: only
    /// passed back to the SDK or dropped.
    Opaque,
    /// An SDK object of one of these receivers (or `null`).
    Object(Vec<String>),
    /// An array whose items hold SDK objects.
    List(Box<Kind>),
    /// A fixed-length array, by position.
    Tuple(Vec<Kind>),
    /// A plain object, listing only its fields that are not data.
    Record(BTreeMap<String, Kind>),
    /// A named record, defined in [`KindTable::types`].
    Shape(String),
    /// A native promise of this.
    Promise(Box<Kind>),
    /// An SDK async iterable yielding this.
    Stream(Box<Kind>),
    /// A union of records or classes, for the analyzer to join.
    OneOf(Vec<Kind>),
}

/// A member read without a call: `task.id`, `macro.tasks`, `doc.access`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Prop {
    /// What reading it gives.
    pub kind: Kind,
    /// Reading it reaches Macro (a getter returning a promise).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub request: bool,
    /// The hint class; present whenever `request` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<Hint>,
    /// The TSDoc's first sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// A member called: a method, or a property holding a function.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Call {
    /// What calling it gives.
    pub returns: Kind,
    /// Calling it can reach Macro. A selector (`tasks.byId(id)`) can't, and
    /// needs no permission.
    pub request: bool,
    /// The hint class; present whenever `request` is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<Hint>,
    /// A class property holding a function, such as the lazy field
    /// `doc.name()`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lazy: bool,
    /// The class that declares it, when the receiver inherits it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_in: Option<String>,
    /// The TSDoc's first sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// One member of a receiver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Member {
    /// Exists at run time and must not be used: private and protected
    /// members, `toJSON`, statics, members taking a function, and
    /// `@agent-exclude`d ones.
    Hidden,
    /// Read without a call.
    Prop(Prop),
    /// Called.
    Call(Call),
}

impl Member {
    /// Whether using it reaches Macro, and so needs a permission.
    pub fn request(&self) -> bool {
        match self {
            Member::Hidden => false,
            Member::Prop(prop) => prop.request,
            Member::Call(call) => call.request,
        }
    }

    /// Its hint class, if it has one.
    pub fn hint(&self) -> Option<Hint> {
        match self {
            Member::Hidden => None,
            Member::Prop(prop) => prop.hint,
            Member::Call(call) => call.hint,
        }
    }

    /// Its TSDoc's first sentence, if it has one.
    pub fn summary(&self) -> Option<&str> {
        match self {
            Member::Hidden => None,
            Member::Prop(prop) => prop.summary.as_deref(),
            Member::Call(call) => call.summary.as_deref(),
        }
    }
}

/// Something SDK members hang off: the root, a namespace, a class, or a
/// sub-object of one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Receiver {
    /// For a class receiver, the SDK class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// For a class receiver, the SDK class it extends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// The permission entity its members belong to.
    pub entity: String,
    /// Every member an instance has, inherited ones included, by name.
    pub members: BTreeMap<String, Member>,
}

/// One permission entity, as settings screens list it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entity {
    /// Its name, e.g. `account_managers`.
    pub entity: String,
    /// A human label, e.g. `Account managers`.
    pub label: String,
    /// What it covers.
    pub description: String,
}

/// The generated table, as `kinds.json` spells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KindTableData {
    /// The format's version.
    pub version: u32,
    /// The fingerprint of the SDK build it was generated from.
    pub sdk: String,
    /// What `main`'s parameter holds: `macro`, `session`, `execution`.
    pub context: BTreeMap<String, Kind>,
    /// Every receiver, by name.
    pub receivers: BTreeMap<String, Receiver>,
    /// Names usable in type annotations: SDK classes, `Macro`, shapes.
    pub types: BTreeMap<String, Kind>,
    /// Receivers whose instances may be returned in `images`.
    pub images: Vec<String>,
    /// Extra fields readable on a caught error, all data.
    pub error_fields: Vec<String>,
    /// Every entity a request-making member belongs to.
    pub entities: Vec<Entity>,
}

/// What `lookup(C, m)` answers (the grammar's section 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup<'a> {
    /// A method, or a property holding a function.
    Call(&'a Call),
    /// A property or getter read without a call.
    Prop(&'a Prop),
    /// It exists at run time and must not be used.
    Hidden,
    /// An instance of the receiver has no such property (or there is no such
    /// receiver).
    Absent,
}

/// One member, with where it sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemberRef<'a> {
    /// `<receiver>.<member>`, the key policies are written in.
    pub key: &'a str,
    /// The receiver's name.
    pub receiver: &'a str,
    /// The member's name.
    pub name: &'a str,
    /// The receiver's permission entity.
    pub entity: &'a str,
    /// The member itself.
    pub member: &'a Member,
}

/// Why a kind table can't be loaded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KindTableError {
    /// The JSON doesn't have the table's shape.
    #[error("the kind table is not valid JSON of its format: {0}")]
    Format(String),
    /// A kind names a receiver the table doesn't describe.
    #[error("{at} names the receiver {receiver}, which the table doesn't describe")]
    UnknownReceiver {
        /// Where the kind is.
        at: String,
        /// The missing receiver.
        receiver: String,
    },
    /// A kind names a shape `types` doesn't define.
    #[error("{at} names the shape {shape}, which `types` doesn't define")]
    UnknownShape {
        /// Where the kind is.
        at: String,
        /// The missing shape.
        shape: String,
    },
    /// A usable member has a name the analyzer must never resolve.
    #[error("{key} is usable but named like a prototype or banned property")]
    ReservedName {
        /// The member's key.
        key: String,
    },
    /// A request-making member has no hint class.
    #[error("{key} makes a request but has no hint")]
    MissingHint {
        /// The member's key.
        key: String,
    },
    /// An image receiver lacks a hidden `toJSON`.
    #[error("the image receiver {receiver} has no hidden toJSON")]
    ImageWithoutToJson {
        /// The receiver.
        receiver: String,
    },
    /// An entity a request-making member belongs to isn't listed.
    #[error("{key} belongs to the entity {entity}, which `entities` doesn't list")]
    UnknownEntity {
        /// The member's key.
        key: String,
        /// The missing entity.
        entity: String,
    },
    /// A format version this loader does not read.
    #[error("the kind table has version {0}; this loader reads version {VERSION}")]
    Version(u32),
    /// `context` names something `main` cannot receive.
    #[error("`context` names {name}; only macro, session and execution are allowed")]
    UnknownContext {
        /// The name.
        name: String,
    },
    /// An `object` kind with no receivers (a receiver set is never empty).
    #[error("{at} is an object kind with no receivers")]
    EmptyReceivers {
        /// Where the kind is.
        at: String,
    },
    /// A member marked free whose value is a promise or a stream: getting
    /// one means a request was started (N9 of the spec's generator notes).
    #[error("{key} returns a promise or a stream but is marked request: false")]
    FreeRequest {
        /// The member's key.
        key: String,
    },
    /// A shape that refers to itself, directly or through other shapes.
    #[error("the shape {shape} refers to itself")]
    RecursiveShape {
        /// The shape.
        shape: String,
    },
}

/// Something the loader accepted but the analyzer reads differently than
/// written: a `oneOf` whose variants have no join at some position, which it
/// reads as `opaque` there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindTableWarning {
    /// Where the kind is, e.g. `search.all`.
    pub at: String,
    /// What happens to it.
    pub message: String,
}

/// The format version this loader reads.
pub const VERSION: u32 = 1;

/// The names `main`'s parameter may receive from the table (`module` is the
/// host's, not the SDK's).
const CONTEXT_NAMES: [&str; 3] = ["macro", "session", "execution"];

/// Names no usable member may have: `then` (an SDK object is never a
/// thenable), `Object.prototype`'s, and the grammar's banned names (G7).
const RESERVED_NAMES: [&str; 15] = [
    "then",
    "constructor",
    "prototype",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "toJSON",
];

const TO_JSON: &str = "toJSON";

/// A loaded, checked kind table with its lookups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindTable {
    data: KindTableData,
    /// Each member key's receiver and member name.
    keys: HashMap<String, (String, String)>,
    /// Every `oneOf` that has no join.
    warnings: Vec<KindTableWarning>,
}

#[cfg(feature = "embedded")]
static EMBEDDED: LazyLock<Result<KindTable, KindTableError>> =
    LazyLock::new(|| KindTable::from_json(code_mode_assets::KINDS));

/// The table generated from the SDK this build bundles (feature `embedded`,
/// on by default, which builds the code-mode assets).
#[cfg(feature = "embedded")]
pub fn embedded() -> Result<&'static KindTable, KindTableError> {
    EMBEDDED.as_ref().map_err(Clone::clone)
}

impl KindTable {
    /// Parse and check a table: every receiver and shape a kind names exists,
    /// no usable member has a reserved name, every request-making member has
    /// a hint and a listed entity, and every image receiver hides `toJSON`.
    pub fn from_json(json: &str) -> Result<Self, KindTableError> {
        let data: KindTableData = serde_json::from_str(json)
            .map_err(|error| KindTableError::Format(error.to_string()))?;
        Self::new(data)
    }

    /// Check an already parsed table, as [`KindTable::from_json`] does.
    pub fn new(data: KindTableData) -> Result<Self, KindTableError> {
        if data.version != VERSION {
            return Err(KindTableError::Version(data.version));
        }
        for (name, kind) in &data.context {
            if !CONTEXT_NAMES.contains(&name.as_str()) {
                return Err(KindTableError::UnknownContext { name: name.clone() });
            }
            check_kind(&data, kind, &format!("context.{name}"))?;
        }
        check_shapes_acyclic(&data)?;
        for (name, kind) in &data.types {
            check_kind(&data, kind, &format!("types.{name}"))?;
        }
        let entities: Vec<&str> = data
            .entities
            .iter()
            .map(|entity| entity.entity.as_str())
            .collect();
        let mut keys = HashMap::new();
        for (receiver_name, receiver) in &data.receivers {
            for (name, member) in &receiver.members {
                let key = format!("{receiver_name}.{name}");
                let kind = match member {
                    Member::Hidden => None,
                    Member::Prop(prop) => Some(&prop.kind),
                    Member::Call(call) => Some(&call.returns),
                };
                if let Some(kind) = kind {
                    if RESERVED_NAMES.contains(&name.as_str()) {
                        return Err(KindTableError::ReservedName { key });
                    }
                    if !member.request() && matches!(kind, Kind::Promise(_) | Kind::Stream(_)) {
                        return Err(KindTableError::FreeRequest { key });
                    }
                    check_kind(&data, kind, &key)?;
                }
                if member.request() {
                    if member.hint().is_none() {
                        return Err(KindTableError::MissingHint { key });
                    }
                    if !entities.contains(&receiver.entity.as_str()) {
                        return Err(KindTableError::UnknownEntity {
                            key,
                            entity: receiver.entity.clone(),
                        });
                    }
                }
                keys.insert(key, (receiver_name.clone(), name.clone()));
            }
        }
        for image in &data.images {
            let hides = data
                .receivers
                .get(image)
                .and_then(|receiver| receiver.members.get(TO_JSON))
                .is_some_and(|member| *member == Member::Hidden);
            if !hides {
                return Err(KindTableError::ImageWithoutToJson {
                    receiver: image.clone(),
                });
            }
        }
        let mut table = Self {
            data,
            keys,
            warnings: Vec::new(),
        };
        table.warnings = table.one_of_warnings();
        Ok(table)
    }

    /// Every `oneOf` in the table that has no join; the analyzer reads each
    /// as `opaque`.
    pub fn warnings(&self) -> &[KindTableWarning] {
        &self.warnings
    }

    /// The join of a `oneOf`'s variants (5.1): field by field and element by
    /// element, which is sound for a value the SDK has just produced (no
    /// program holds it yet), so containers join covariantly here, unlike
    /// the analyzer's own join. A field missing from a variant is absent
    /// there (the generator lists, in each variant, every field some variant
    /// holds a non-data value in). Where two variants have no join (data in
    /// one, an SDK object in the other) that position is `opaque`: a value
    /// the analyzer only passes back to the SDK or drops, which is sound for
    /// either variant. [`KindTable::warnings`] lists each such `oneOf`.
    pub fn join_one_of(&self, variants: &[Kind]) -> Kind {
        self.join_variants(variants, &mut 0)
    }

    fn join_variants(&self, variants: &[Kind], conflicts: &mut usize) -> Kind {
        let Some((first, rest)) = variants.split_first() else {
            *conflicts += 1;
            return Kind::Opaque;
        };
        rest.iter().fold(first.clone(), |joined, variant| {
            self.join_kinds(&joined, variant, conflicts)
        })
    }

    /// The join of two kinds, as [`KindTable::join_one_of`] joins variants,
    /// counting the positions that became `opaque`.
    fn join_kinds(&self, left: &Kind, right: &Kind, conflicts: &mut usize) -> Kind {
        let (Some(left), Some(right)) = (self.resolve_shape(left), self.resolve_shape(right))
        else {
            *conflicts += 1;
            return Kind::Opaque;
        };

        if self.is_data(left) && self.is_data(right) {
            return Kind::Data;
        }

        match (left, right) {
            (Kind::Object(left), Kind::Object(right)) => {
                let mut receivers: Vec<String> = left.iter().chain(right).cloned().collect();
                receivers.sort();
                receivers.dedup();
                Kind::Object(receivers)
            }
            (Kind::List(left), Kind::List(right)) => {
                Kind::List(Box::new(self.join_kinds(left, right, conflicts)))
            }
            (Kind::Promise(left), Kind::Promise(right)) => {
                Kind::Promise(Box::new(self.join_kinds(left, right, conflicts)))
            }
            (Kind::Stream(left), Kind::Stream(right)) => {
                Kind::Stream(Box::new(self.join_kinds(left, right, conflicts)))
            }
            (Kind::Tuple(left), Kind::Tuple(right)) if left.len() == right.len() => Kind::Tuple(
                left.iter()
                    .zip(right)
                    .map(|(left, right)| self.join_kinds(left, right, conflicts))
                    .collect(),
            ),
            (Kind::Record(left), Kind::Record(right)) => {
                let mut fields = left.clone();
                for (name, kind) in right {
                    let joined = match fields.get(name) {
                        Some(existing) => self.join_kinds(existing, kind, conflicts),
                        None => kind.clone(),
                    };
                    fields.insert(name.clone(), joined);
                }
                Kind::Record(fields)
            }
            (Kind::OneOf(variants), other) | (other, Kind::OneOf(variants)) => {
                let joined = self.join_variants(variants, conflicts);
                self.join_kinds(&joined, other, conflicts)
            }
            (Kind::Opaque, Kind::Opaque) => Kind::Opaque,
            _ => {
                *conflicts += 1;
                Kind::Opaque
            }
        }
    }

    /// A kind with any `shape` reference at its top followed (the loader
    /// refuses recursive shapes, so this ends).
    fn resolve_shape<'a>(&'a self, kind: &'a Kind) -> Option<&'a Kind> {
        let mut current = kind;
        for _ in 0..=self.data.types.len() {
            match current {
                Kind::Shape(name) => current = self.data.types.get(name)?,
                other => return Some(other),
            }
        }
        None
    }

    /// Whether a kind holds only data: the analyzer reads a list, tuple or
    /// record of data as data.
    fn is_data(&self, kind: &Kind) -> bool {
        match self.resolve_shape(kind) {
            Some(Kind::Data) => true,
            Some(Kind::List(item)) => self.is_data(item),
            Some(Kind::Tuple(items)) => items.iter().all(|item| self.is_data(item)),
            Some(Kind::Record(fields)) => fields.values().all(|item| self.is_data(item)),
            Some(Kind::OneOf(variants)) => variants.iter().all(|item| self.is_data(item)),
            _ => false,
        }
    }

    fn one_of_warnings(&self) -> Vec<KindTableWarning> {
        let mut warnings = Vec::new();
        let mut visit =
            |kind: &Kind, at: String| self.collect_one_of_warnings(kind, &at, &mut warnings);

        for (name, kind) in &self.data.context {
            visit(kind, format!("context.{name}"));
        }
        for (name, kind) in &self.data.types {
            visit(kind, format!("types.{name}"));
        }
        for (receiver_name, receiver) in &self.data.receivers {
            for (name, member) in &receiver.members {
                match member {
                    Member::Hidden => {}
                    Member::Prop(prop) => visit(&prop.kind, format!("{receiver_name}.{name}")),
                    Member::Call(call) => visit(&call.returns, format!("{receiver_name}.{name}")),
                }
            }
        }
        warnings
    }

    fn collect_one_of_warnings(&self, kind: &Kind, at: &str, warnings: &mut Vec<KindTableWarning>) {
        match kind {
            Kind::Data | Kind::Opaque | Kind::Object(_) | Kind::Shape(_) => {}
            Kind::List(item) | Kind::Promise(item) | Kind::Stream(item) => {
                self.collect_one_of_warnings(item, at, warnings);
            }
            Kind::Tuple(items) => {
                for item in items {
                    self.collect_one_of_warnings(item, at, warnings);
                }
            }
            Kind::Record(fields) => {
                for item in fields.values() {
                    self.collect_one_of_warnings(item, at, warnings);
                }
            }
            Kind::OneOf(variants) => {
                for item in variants {
                    self.collect_one_of_warnings(item, at, warnings);
                }
                let mut conflicts = 0;
                self.join_variants(variants, &mut conflicts);
                if conflicts > 0 {
                    warnings.push(KindTableWarning {
                        at: at.to_owned(),
                        message: format!(
                            "a `oneOf` whose variants have no join at {conflicts} position(s), read as opaque there"
                        ),
                    });
                }
            }
        }
    }

    /// The table as generated.
    pub fn data(&self) -> &KindTableData {
        &self.data
    }

    /// The SDK fingerprint it was generated from.
    pub fn sdk(&self) -> &str {
        &self.data.sdk
    }

    /// A receiver by name (`macro`, `tasks`, `Task`, `Task.access`).
    pub fn receiver(&self, name: &str) -> Option<&Receiver> {
        self.data.receivers.get(name)
    }

    /// What member `name` of `receiver` is.
    pub fn lookup(&self, receiver: &str, name: &str) -> Lookup<'_> {
        match self
            .receiver(receiver)
            .and_then(|found| found.members.get(name))
        {
            None => Lookup::Absent,
            Some(Member::Hidden) => Lookup::Hidden,
            Some(Member::Prop(prop)) => Lookup::Prop(prop),
            Some(Member::Call(call)) => Lookup::Call(call),
        }
    }

    /// A member by its key (`Task.rename`, `Document.access.grant`).
    pub fn member(&self, key: &str) -> Option<MemberRef<'_>> {
        let (key, (receiver_name, name)) = self.keys.get_key_value(key)?;
        let receiver = self.data.receivers.get(receiver_name)?;
        Some(MemberRef {
            key,
            receiver: receiver_name,
            name,
            entity: &receiver.entity,
            member: receiver.members.get(name)?,
        })
    }

    /// A member of an SDK class by class and member name (`Task`, `rename`).
    pub fn class_member(&self, class: &str, name: &str) -> Option<MemberRef<'_>> {
        self.receiver(class)
            .filter(|receiver| receiver.class.as_deref() == Some(class))
            .and(self.member(&format!("{class}.{name}")))
    }

    /// Every member, in key order within receivers in name order.
    pub fn members(&self) -> impl Iterator<Item = MemberRef<'_>> {
        self.data
            .receivers
            .iter()
            .flat_map(move |(receiver_name, receiver)| {
                receiver.members.iter().filter_map(move |(name, member)| {
                    let (key, _) = self
                        .keys
                        .get_key_value(&format!("{receiver_name}.{name}"))?;
                    Some(MemberRef {
                        key,
                        receiver: receiver_name,
                        name,
                        entity: &receiver.entity,
                        member,
                    })
                })
            })
    }

    /// Every member a policy can name: those that make a request.
    pub fn permission_members(&self) -> impl Iterator<Item = MemberRef<'_>> {
        self.members().filter(|found| found.member.request())
    }

    /// Every entity, with its label.
    pub fn entities(&self) -> &[Entity] {
        &self.data.entities
    }

    /// An entity by name.
    pub fn entity(&self, entity: &str) -> Option<&Entity> {
        self.data
            .entities
            .iter()
            .find(|found| found.entity == entity)
    }

    /// The request-making members of `entity` with hint `hint`.
    pub fn members_by(&self, entity: &str, hint: Hint) -> Vec<MemberRef<'_>> {
        self.permission_members()
            .filter(|found| found.entity == entity && found.member.hint() == Some(hint))
            .collect()
    }

    /// What `GET /agent-permissions/catalog` answers: the kinds, and every
    /// entity with its label and the members a policy can name.
    pub fn catalog(&self) -> Catalog {
        let entities = self
            .data
            .entities
            .iter()
            .map(|entity| CatalogEntity {
                entity: entity.entity.clone(),
                label: entity.label.clone(),
                description: entity.description.clone(),
                methods: self
                    .permission_members()
                    .filter(|found| found.entity == entity.entity)
                    .filter_map(|found| {
                        Some(CatalogMethod {
                            method: found.key.to_owned(),
                            kind: found.member.hint()?,
                            summary: found.member.summary().unwrap_or_default().to_owned(),
                        })
                    })
                    .collect(),
            })
            .collect();
        Catalog {
            kinds: vec![Hint::Read, Hint::Write, Hint::Send, Hint::Delete],
            entities,
        }
    }
}

/// Refuses a shape that refers to itself, directly or through others.
fn check_shapes_acyclic(data: &KindTableData) -> Result<(), KindTableError> {
    /// Shapes being visited, and shapes known to end.
    fn visit<'a>(
        data: &'a KindTableData,
        kind: &'a Kind,
        open: &mut Vec<&'a str>,
        done: &mut std::collections::HashSet<&'a str>,
    ) -> Result<(), KindTableError> {
        match kind {
            Kind::Data | Kind::Opaque | Kind::Object(_) => Ok(()),
            Kind::Shape(name) => {
                if done.contains(name.as_str()) {
                    return Ok(());
                }
                if open.contains(&name.as_str()) {
                    return Err(KindTableError::RecursiveShape {
                        shape: name.clone(),
                    });
                }
                let Some(definition) = data.types.get(name) else {
                    return Ok(());
                };
                open.push(name);
                visit(data, definition, open, done)?;
                open.pop();
                done.insert(name);
                Ok(())
            }
            Kind::List(item) | Kind::Promise(item) | Kind::Stream(item) => {
                visit(data, item, open, done)
            }
            Kind::Tuple(items) | Kind::OneOf(items) => items
                .iter()
                .try_for_each(|item| visit(data, item, open, done)),
            Kind::Record(fields) => fields
                .values()
                .try_for_each(|item| visit(data, item, open, done)),
        }
    }

    let mut done = std::collections::HashSet::new();
    for (name, definition) in &data.types {
        let mut open = vec![name.as_str()];
        visit(data, definition, &mut open, &mut done)?;
        done.insert(name.as_str());
    }
    Ok(())
}

fn check_kind(data: &KindTableData, kind: &Kind, at: &str) -> Result<(), KindTableError> {
    match kind {
        Kind::Data | Kind::Opaque => Ok(()),
        Kind::Object(receivers) => {
            if receivers.is_empty() {
                return Err(KindTableError::EmptyReceivers { at: at.to_owned() });
            }
            for receiver in receivers {
                if !data.receivers.contains_key(receiver) {
                    return Err(KindTableError::UnknownReceiver {
                        at: at.to_owned(),
                        receiver: receiver.clone(),
                    });
                }
            }
            Ok(())
        }
        Kind::Shape(shape) => {
            if data.types.contains_key(shape) {
                Ok(())
            } else {
                Err(KindTableError::UnknownShape {
                    at: at.to_owned(),
                    shape: shape.clone(),
                })
            }
        }
        Kind::List(item) | Kind::Promise(item) | Kind::Stream(item) => check_kind(data, item, at),
        Kind::Tuple(items) | Kind::OneOf(items) => {
            items.iter().try_for_each(|item| check_kind(data, item, at))
        }
        Kind::Record(fields) => fields
            .values()
            .try_for_each(|item| check_kind(data, item, at)),
    }
}

/// The permission catalog the settings screens show
/// (`GET /agent-permissions/catalog`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    /// The permission kinds, in display order.
    pub kinds: Vec<Hint>,
    /// Every entity with members a policy can name.
    pub entities: Vec<CatalogEntity>,
}

/// One entity in the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntity {
    /// Its name, e.g. `tasks`.
    pub entity: String,
    /// A human label, e.g. `Tasks`.
    pub label: String,
    /// What it covers.
    pub description: String,
    /// The members a policy can name, by key.
    pub methods: Vec<CatalogMethod>,
}

/// One member a policy can name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMethod {
    /// Its key, e.g. `Task.rename`.
    pub method: String,
    /// Its permission kind.
    pub kind: Hint,
    /// What it does, in one sentence.
    pub summary: String,
}

#[cfg(test)]
mod test;
