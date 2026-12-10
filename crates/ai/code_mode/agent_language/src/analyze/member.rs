//! Member access: K-SDKPROP, K-MEMBER, K-RAW and K-INDEX.

use std::collections::BTreeSet;

use super::Analyzer;
use super::annot::number_key;
use super::expr::strip_parens;
use super::messages::{describe, member_list, prototype_nouns, receiver_noun, receivers_noun};
use super::method_names::METHOD_NAMES;
use super::report::Resolved;
use crate::ast::{Expression, ExpressionKind, Ident};
use crate::diagnostic::{ErrorCode, Span};
use crate::kinds::{Kind, Receiver};
use crate::table::Member;

/// The fields every caught value has (K-MEMBER on `Unknown`).
const ERROR_BASICS: [&str; 3] = ["message", "name", "stack"];

/// The prototypes defining a built-in method name, when it is one (MethodNames).
pub(super) fn method_prototypes(name: &str) -> Option<&'static [&'static str]> {
    METHOD_NAMES
        .binary_search_by(|(candidate, _)| (*candidate).cmp(name))
        .ok()
        .and_then(|index| METHOD_NAMES.get(index))
        .map(|(_, prototypes)| *prototypes)
}

impl Analyzer<'_> {
    /// K-RAW: a `Raw` expression outside the positions that turn it into a primitive.
    pub(super) fn raw_error(&mut self, expression: &Expression) {
        let expression = strip_parens(expression);

        match &expression.kind {
            ExpressionKind::Member {
                object, property, ..
            } => {
                let prototypes = method_prototypes(&property.name).unwrap_or(&[]);
                let nouns = prototype_nouns(prototypes);
                let object_text = self.text(object.span);
                self.error(
                    ErrorCode::Raw,
                    property.span,
                    format!(
                        "`.{}` read as a value; `{}` is also a built-in method of {nouns}",
                        property.name, property.name
                    ),
                    format!(
                        "on {} this expression would be a function, and data must never hold one",
                        singular_nouns(prototypes)
                    ),
                    Some(format!(
                        "String({object_text}.{name})   (or Number(…), a template `${{{object_text}.{name}}}`, or a comparison)",
                        name = property.name
                    )),
                );
            }
            _ => {
                let text = self.text(expression.span);
                self.error(
                    ErrorCode::Raw,
                    expression.span,
                    format!("`{text}`, which may hold a built-in method, used as a value"),
                    "a field named like a built-in method may be a function, and data must never hold one",
                    Some(format!("String({text})   (or Number(…), a template, or a comparison)")),
                );
            }
        }
    }

    /// K-SDKPROP and K-MEMBER: `e.p` read without a call.
    pub(super) fn member(&mut self, object: &Expression, property: &Ident) -> Option<Kind> {
        // `x.length` leaves a pending `x` pending.
        if property.name == "length"
            && let Some((_, start)) = self.pending_binding(object)
        {
            return Some(if start == Kind::Empty {
                Kind::Num
            } else {
                Kind::Data
            });
        }

        if let Some(kind) = self.builtin_member(object, property) {
            return kind;
        }

        let object_kind = self.value(object)?;
        self.read_member(object.span, &object_kind, property)
    }

    /// The read `e.p` on a value of a known kind (also used by K-DESTRUCT).
    pub(super) fn read_member(
        &mut self,
        object: Span,
        object_kind: &Kind,
        property: &Ident,
    ) -> Option<Kind> {
        let name = property.name.as_str();

        match object_kind {
            Kind::Obj(receivers) => self.sdk_property(object, receivers, property),
            // K-MEMBER on data.
            Kind::Data | Kind::Num | Kind::Empty => Some(data_member(name)),
            Kind::Record(fields) => Some(match fields.get(name) {
                Some(kind) => kind.clone(),
                None => data_member(name),
            }),
            Kind::List(_) | Kind::Tuple(_) if name == "length" => Some(Kind::Num),
            Kind::Unknown => {
                if ERROR_BASICS.contains(&name)
                    || self.table.error_fields().iter().any(|field| field == name)
                {
                    return Some(Kind::Data);
                }
                let readable = self.unknown_fields();
                let text = self.text(object);
                self.error(
                    ErrorCode::Unknown,
                    property.span,
                    format!("`.{name}` on a caught value"),
                    format!("what was thrown is not known; only {readable} can be read"),
                    Some(format!(
                        "{text} instanceof Error ? {text}.message : String({text})"
                    )),
                );
                None
            }
            other => {
                self.no_member_on(object, other, property);
                None
            }
        }
    }

    /// E-NOMEMBER on a kind that has no members (lists, promises, streams, …).
    pub(super) fn no_member_on(&mut self, object: Span, kind: &Kind, property: &Ident) {
        let text = self.text(object);
        let name = &property.name;
        let (why, write) = match kind {
            Kind::Promise(_) => (
                "a promise has no fields or methods of its value".to_string(),
                format!("await it first: (await {text}).{name}"),
            ),
            Kind::Stream(_) => (
                "a stream is only iterated with `for await`".to_string(),
                format!("for await (const item of {text}) {{ … }}"),
            ),
            Kind::List(_) | Kind::Tuple(_) => (
                "an array of SDK objects has `length`, an index and its array methods, nothing else".to_string(),
                format!("{text}[0].{name}, or `for (const item of {text})`"),
            ),
            Kind::Nil => ("`null` and `undefined` have no members".to_string(), "test it first".to_string()),
            _ => (
                "this value can only be passed back to the SDK".to_string(),
                "pass it to the SDK call that needs it".to_string(),
            ),
        };

        self.error(
            ErrorCode::NoMember,
            property.span,
            format!("`{name}` on {}", describe(kind)),
            why,
            Some(write),
        );
    }

    /// The fields a caught value has, in words.
    pub(super) fn unknown_fields(&self) -> String {
        let mut names: Vec<String> = ERROR_BASICS
            .iter()
            .map(|name| format!("`{name}`"))
            .collect();
        names.extend(
            self.table
                .error_fields()
                .iter()
                .map(|name| format!("`{name}`")),
        );

        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.join(""),
        }
    }

    /// K-SDKPROP.
    pub(super) fn sdk_property(
        &mut self,
        object: Span,
        receivers: &BTreeSet<Receiver>,
        property: &Ident,
    ) -> Option<Kind> {
        let name = property.name.as_str();
        let lookups: Vec<(&str, Member)> = receivers
            .iter()
            .map(|receiver| (receiver.as_ref(), self.table.lookup(receiver, name)))
            .collect();

        // The keys first, so an error below never drops one.
        for (receiver, lookup) in &lookups {
            if let Member::Prop(prop) = lookup
                && prop.request
            {
                let resolved = Resolved {
                    receiver,
                    member: name,
                    request: true,
                    hint: prop.hint,
                    declared_in: None,
                };
                self.report.member(&resolved, property.span);
            }
        }

        if let Some((receiver, _)) = lookups.iter().find(|(_, lookup)| *lookup == Member::Hidden) {
            self.hidden(receiver, property);
            return None;
        }

        if let Some((receiver, _)) = lookups
            .iter()
            .find(|(_, lookup)| matches!(lookup, Member::Call(_)))
        {
            let text = self.text(object);
            self.error(
                ErrorCode::Uncalled,
                property.span,
                format!("`{receiver}.{name}` read without being called"),
                "every SDK call must be written as `object.method(…)` so its permission can be checked before the program runs",
                Some(format!(
                    "call it where you need it: `await {text}.{name}(…)`; to reuse it, wrap it: `const {name} = (…) => {text}.{name}(…);`"
                )),
            );
            return None;
        }

        let mut joined: Option<Kind> = None;
        for (_, lookup) in &lookups {
            if let Member::Prop(prop) = lookup {
                joined = match joined {
                    None => Some(prop.kind.clone()),
                    Some(previous) => match previous.join(&prop.kind) {
                        Some(join) => Some(join),
                        None => {
                            self.error(
                                ErrorCode::Mixed,
                                property.span,
                                format!(
                                    "`.{name}`, which is {} on one class and {} on another",
                                    describe(&previous),
                                    describe(&prop.kind)
                                ),
                                "a value is an SDK object or plain data, never either",
                                Some("read it from one class at a time".to_string()),
                            );
                            return None;
                        }
                    },
                };
            }
        }

        if joined.is_none() {
            let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
            self.no_sdk_member(&names, property, false);
        }

        joined
    }

    /// G7, again where a literal key becomes a member name (the parser checks
    /// the written forms; this also catches any form it does not see, such as
    /// a parenthesized key). Returns whether the name is banned.
    pub(super) fn banned_key(&mut self, name: &str, span: Span) -> bool {
        if !crate::parser::is_banned(name) {
            return false;
        }

        self.error(
            ErrorCode::Banned,
            span,
            format!("`{name}`, a property name that cannot be used"),
            "`constructor`, `prototype`, `__proto__` and the accessor helpers lead from a value to the Function constructor, a prototype object or an accessor",
            Some("this name cannot be used".to_string()),
        );
        true
    }

    /// E-HIDDEN.
    pub(super) fn hidden(&mut self, receiver: &str, property: &Ident) {
        let usable = super::messages::member_list(&self.table, &[receiver], "");
        let noun = receiver_noun(receiver);
        // `member_list` starts with the receiver noun and "has:".
        let members = usable
            .split_once(" has: ")
            .map(|(_, rest)| {
                rest.split(" (ReadCodeDocs")
                    .next()
                    .unwrap_or(rest)
                    .to_string()
            })
            .unwrap_or_default();

        self.error(
            ErrorCode::Hidden,
            property.span,
            format!("`{}`, an internal member of {noun}", property.name),
            "only the public SDK is available",
            Some(format!(
                "use the SDK method for what you need; {noun} has: {members} (see DescribeCodeTools)"
            )),
        );
    }

    /// E-NOMEMBER on SDK receivers.
    pub(super) fn no_sdk_member(&mut self, receivers: &[&str], property: &Ident, called: bool) {
        let noun = receivers_noun(receivers.iter().copied());
        let found = if receivers.len() == 1 {
            format!("`{}`, which {noun} does not have", property.name)
        } else {
            format!(
                "`{}`, which none of {} has",
                property.name,
                receivers.join(", ")
            )
        };
        let why = if called {
            "the call cannot be matched to an SDK method"
        } else {
            "the property cannot be matched to an SDK member"
        };
        let write = member_list(&self.table, receivers, &property.name);
        self.error(ErrorCode::NoMember, property.span, found, why, Some(write));
    }

    /// K-INDEX.
    pub(super) fn index(
        &mut self,
        whole: &Expression,
        object: &Expression,
        index: &Expression,
    ) -> Option<Kind> {
        let object_kind = self.value(object)?;

        if let Kind::Obj(receivers) = &object_kind {
            let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
            self.sdk_index(whole, object, index, &names);
            return None;
        }

        // `e["p"]` is read as `e.p`.
        if let ExpressionKind::String(key) = &strip_parens(index).kind {
            let property = Ident {
                name: key.to_string_lossy(),
                span: index.span,
            };
            if self.banned_key(&property.name, index.span) {
                return None;
            }
            return self.read_member(object.span, &object_kind, &property);
        }

        let literal = match &strip_parens(index).kind {
            ExpressionKind::Number(value) => Some(*value),
            _ => None,
        };

        let key_kind = self.value(index)?;
        if !matches!(key_kind, Kind::Num | Kind::Nil) {
            let text = self.text(index.span);
            let object_text = self.text(object.span);
            self.error(
                ErrorCode::Key,
                index.span,
                format!("`[{text}]` with a key that is not a number"),
                "a computed key could name a built-in member such as `constructor`, so data is read by fixed name or numeric index",
                Some(format!(
                    "use a Map (`{object_text}.get({text})`), loop with `Object.entries({object_text})`, or a fixed name (`{object_text}.name`); for an array position use `[Number({text})]`"
                )),
            );
            return None;
        }

        match object_kind {
            Kind::Data | Kind::Num | Kind::Empty => Some(Kind::Data),
            Kind::List(element) => Some(element.as_ref().clone()),
            Kind::Tuple(positions) => match literal {
                Some(value) => Some(tuple_position(&positions, value)),
                None => self.join_positions(&positions, index.span),
            },
            other => {
                let text = self.text(object.span);
                self.error(
                    ErrorCode::Index,
                    whole.span,
                    format!("`[…]` on {} (`{text}`)", describe(&other)),
                    "only plain data and lists are read by index",
                    Some(match other {
                        Kind::Promise(_) => format!("await it first: (await {text})[…]"),
                        Kind::Record(_) => format!("read its fields by name: `{text}.name`"),
                        _ => "read it another way".to_string(),
                    }),
                );
                None
            }
        }
    }

    /// E-INDEX on an SDK object.
    pub(super) fn sdk_index(
        &mut self,
        whole: &Expression,
        object: &Expression,
        index: &Expression,
        receivers: &[&str],
    ) {
        let text = self.text(object.span);
        let write = match &strip_parens(index).kind {
            ExpressionKind::String(key) => format!("{text}.{}", key.to_string_lossy()),
            _ => format!("{text}.member"),
        };
        let _ = receivers;
        self.error(
            ErrorCode::Index,
            whole.span,
            format!("`[…]` on an SDK object (`{text}`)"),
            "SDK members are named with a dot so every call is visible",
            Some(write),
        );
    }

    /// The join of a tuple's positions (K-INDEX with a non-literal index, K-FOR, K-LISTCALL).
    pub(super) fn join_positions(&mut self, positions: &[Kind], span: Span) -> Option<Kind> {
        let mut joined = Kind::Nil;
        for position in positions {
            match joined.join(position) {
                Some(join) => joined = join,
                None => {
                    self.error(
                        ErrorCode::Mixed,
                        span,
                        format!(
                            "one value from an array holding {} and {}",
                            describe(&joined),
                            describe(position)
                        ),
                        "a value is an SDK object or plain data, never either",
                        Some("read each position with a fixed index (`[0]`, `[1]`)".to_string()),
                    );
                    return None;
                }
            }
        }
        Some(joined)
    }
}

/// K-MEMBER on data: a built-in method name reads as `Raw`.
fn data_member(name: &str) -> Kind {
    if method_prototypes(name).is_some() {
        Kind::Raw
    } else {
        Kind::Data
    }
}

/// A tuple position by literal index; out of range is `undefined`.
fn tuple_position(positions: &[Kind], value: f64) -> Kind {
    // The literal names the position whose key is its text ("1"); a
    // fraction or a position past the end reads `undefined`.
    number_key(value)
        .parse::<usize>()
        .ok()
        .and_then(|index| positions.get(index))
        .cloned()
        .unwrap_or(Kind::Nil)
}

/// "a string or array" from a prototype list.
fn singular_nouns(prototypes: &[&str]) -> String {
    let plural = prototype_nouns(prototypes);
    if prototypes.is_empty() {
        return "a plain data value".to_string();
    }

    let singular: Vec<String> = plural
        .replace(" and ", ", ")
        .split(", ")
        .map(|noun| noun.strip_suffix('s').unwrap_or(noun).to_string())
        .collect();

    let first_article = singular
        .first()
        .map(|word| {
            if word.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            }
        })
        .unwrap_or("a");
    format!("{first_article} {}", singular.join(" or "))
}
