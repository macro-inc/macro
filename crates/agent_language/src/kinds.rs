//! Kinds: what the analyzer knows about a value (section 3.1 of the spec).
//!
//! A kind is built only through the constructors on [`Kind`], which keep the
//! invariants 3.1 states: a receiver set is never empty, and a list, tuple or
//! record whose parts are all data is plain `Data`. The order ([`Kind::fits`])
//! and the join ([`Kind::join`]) are exactly 3.1's: containers (`List`,
//! `Tuple`, `Record`, `Stream`) are invariant, `Promise` is covariant.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

/// The name of a receiver: `macro`, `tasks`, `Task`, `Document.access`.
pub type Receiver = Arc<str>;

/// What the analyzer knows about a value.
///
/// Children are shared (`Arc`) so a kind is cheap to clone however deep it is.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// `null` or `undefined`.
    Nil,
    /// A plain data value (the set D of 3.1): no SDK object, function or accessor inside.
    Data,
    /// A number (or nullish); a sub-kind of `Data`, so `x[i]` is known to be an index.
    Num,
    /// Data, or a built-in method function: what `row.values` is when `values` is a method name.
    Raw,
    /// The literal `[]` before anything says what it holds.
    Empty,
    /// A caught value.
    Unknown,
    /// A value the table could not describe: it can be passed back to the SDK or dropped.
    Opaque,
    /// An SDK object whose receiver is one of a non-empty set (or nullish).
    Obj(Arc<BTreeSet<Receiver>>),
    /// A built-in sequence of values of one kind, never data.
    List(Arc<Kind>),
    /// A sequence with one kind per position, not all data.
    Tuple(Arc<[Kind]>),
    /// A plain object listing its non-data fields; other fields are data.
    Record(Arc<BTreeMap<String, Kind>>),
    /// A native promise fulfilling with a value of the kind.
    Promise(Arc<Kind>),
    /// An SDK async iterable yielding values of the kind.
    Stream(Arc<Kind>),
}

impl Kind {
    /// `Obj(S)`, or `None` when the set is empty (a receiver set is never empty).
    pub fn obj<I, R>(receivers: I) -> Option<Kind>
    where
        I: IntoIterator<Item = R>,
        R: Into<Receiver>,
    {
        let set: BTreeSet<Receiver> = receivers.into_iter().map(Into::into).collect();

        if set.is_empty() {
            return None;
        }

        Some(Kind::Obj(Arc::new(set)))
    }

    /// `List(κ)`; a list of data-like values is `Data`.
    pub fn list(element: Kind) -> Kind {
        if element.is_data_like() {
            return Kind::Data;
        }

        Kind::List(Arc::new(element))
    }

    /// `Tuple(κ₁…κₙ)`; a tuple whose positions are all data-like is `Data`.
    /// A position is stored, so an empty array in it is `Data` (see [`Kind::stored`]).
    pub fn tuple(positions: Vec<Kind>) -> Kind {
        if positions.iter().all(Kind::is_data_like) {
            return Kind::Data;
        }

        let positions: Vec<Kind> = positions.into_iter().map(Kind::stored).collect();
        Kind::Tuple(positions.into())
    }

    /// The kind of a value once it is stored where other names can reach it
    /// (a tuple position, a promise, a parameter, a function's result):
    /// `Empty` becomes `Data`. `Empty ⊑ List(κ)` holds only for an array
    /// nothing else can see yet (a literal `[]`, a pending binding), so a
    /// stored empty array must not be viewed as a list of SDK objects.
    pub fn stored(self) -> Kind {
        match self {
            Kind::Empty => Kind::Data,
            other => other,
        }
    }

    /// `Record{…}` of the non-data fields; with none left it is `Data`.
    pub fn record(fields: BTreeMap<String, Kind>) -> Kind {
        let fields: BTreeMap<String, Kind> = fields
            .into_iter()
            .filter(|(_, kind)| !kind.is_data_like())
            .collect();

        if fields.is_empty() {
            return Kind::Data;
        }

        Kind::Record(Arc::new(fields))
    }

    /// `Promise(κ)`; awaiting a promise twice gives the same value, so it is stored.
    pub fn promise(inner: Kind) -> Kind {
        Kind::Promise(Arc::new(inner.stored()))
    }

    /// `Stream(κ)`.
    pub fn stream(inner: Kind) -> Kind {
        Kind::Stream(Arc::new(inner.stored()))
    }

    /// "Data-like": `Nil`, `Num`, `Data` or `Empty`.
    pub fn is_data_like(&self) -> bool {
        matches!(self, Kind::Nil | Kind::Num | Kind::Data | Kind::Empty)
    }

    /// The order of 3.1: `self ⊑ other`, "self fits other".
    pub fn fits(&self, other: &Kind) -> bool {
        if self == other {
            return true;
        }

        match (self, other) {
            (Kind::Nil, _) => true,
            (Kind::Num, Kind::Data | Kind::Raw) => true,
            (Kind::Data, Kind::Raw) => true,
            (Kind::Empty, Kind::Data | Kind::Raw | Kind::List(_)) => true,
            (Kind::Obj(small), Kind::Obj(large)) => small.is_subset(large),
            (Kind::Promise(small), Kind::Promise(large)) => small.fits(large),
            // List, Tuple, Record and Stream fit only when equal (checked above),
            // and nothing else fits anything else.
            _ => false,
        }
    }

    /// The join of 3.1: the least kind both fit, or `None` when there is none.
    ///
    /// Besides the cases 3.1 lists, the least upper bound also exists for
    /// data-like kinds under `Data` (`Empty ⊔ Num = Data`) and under `Raw`
    /// (`Data ⊔ Raw = Raw`), which follow from the order it defines.
    pub fn join(&self, other: &Kind) -> Option<Kind> {
        if self.fits(other) {
            return Some(other.clone());
        }

        if other.fits(self) {
            return Some(self.clone());
        }

        match (self, other) {
            (Kind::Obj(left), Kind::Obj(right)) => {
                let union: BTreeSet<Receiver> = left.union(right).cloned().collect();
                Some(Kind::Obj(Arc::new(union)))
            }
            (Kind::Promise(left), Kind::Promise(right)) => left.join(right).map(Kind::promise),
            // Two different data-like kinds that do not fit each other
            // (`Num` and `Empty`) meet at `Data`.
            (left, right) if left.is_data_like() && right.is_data_like() => Some(Kind::Data),
            // Data-like and `Raw` meet at `Raw`: every data-like kind fits `Raw`,
            // so this arm is reached only through the `fits` checks above.
            _ => None,
        }
    }

    /// `κ` with one `Promise` removed: what awaiting a value of this kind gives.
    pub fn awaited(&self) -> Kind {
        match self {
            Kind::Promise(inner) => inner.as_ref().clone(),
            other => other.clone(),
        }
    }
}

impl fmt::Debug for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

/// The spec's notation: `Obj({Task, Document})`, `List(Obj({Task}))`, `Record{task: …}`.
impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Kind::Nil => write!(formatter, "Nil"),
            Kind::Data => write!(formatter, "Data"),
            Kind::Num => write!(formatter, "Num"),
            Kind::Raw => write!(formatter, "Raw"),
            Kind::Empty => write!(formatter, "Empty"),
            Kind::Unknown => write!(formatter, "Unknown"),
            Kind::Opaque => write!(formatter, "Opaque"),
            Kind::Obj(receivers) => {
                let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
                write!(formatter, "Obj({{{}}})", names.join(", "))
            }
            Kind::List(element) => write!(formatter, "List({element})"),
            Kind::Tuple(positions) => {
                let parts: Vec<String> = positions.iter().map(ToString::to_string).collect();
                write!(formatter, "Tuple({})", parts.join(", "))
            }
            Kind::Record(fields) => {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|(name, kind)| format!("{name}: {kind}"))
                    .collect();
                write!(formatter, "Record{{{}}}", parts.join(", "))
            }
            Kind::Promise(inner) => write!(formatter, "Promise({inner})"),
            Kind::Stream(inner) => write!(formatter, "Stream({inner})"),
        }
    }
}

#[cfg(test)]
mod test;
