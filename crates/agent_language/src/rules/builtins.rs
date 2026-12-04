//! S2: the built-in names and the forms each may appear in.

use crate::ast::Argument;

/// How many arguments a built-in form takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arity {
    /// Any number, spreads included.
    Any,
    /// None.
    Zero,
    /// Exactly one.
    One,
    /// None or one.
    ZeroOrOne,
    /// One or two (`Array.from(e)`, `Array.from(e, f)`).
    OneOrTwo,
    /// Exactly two.
    Two,
    /// At least one (`Object.assign(e, …)`).
    AtLeastOne,
    /// `JSON.stringify(e)` or `JSON.stringify(e, null, n)`.
    Stringify,
}

impl Arity {
    /// Whether `arguments` fit.
    pub(crate) fn accepts(self, arguments: &[Argument]) -> bool {
        let has_spread = arguments
            .iter()
            .any(|a| matches!(a, Argument::Spread { .. }));
        let count = arguments.len();
        match self {
            Self::Any => true,
            _ if has_spread => false,
            Self::Zero => count == 0,
            Self::One => count == 1,
            Self::ZeroOrOne => count <= 1,
            Self::OneOrTwo => count == 1 || count == 2,
            Self::Two => count == 2,
            Self::AtLeastOne => count >= 1,
            Self::Stringify => {
                count == 1
                    || (count == 3
                        && matches!(
                            arguments.get(1),
                            Some(Argument::Expression(e)) if matches!(e.kind, crate::ast::ExpressionKind::Null)
                        ))
            }
        }
    }
}

/// Built-in names used as plain values.
pub(crate) const VALUE_NAMES: &[&str] = &["undefined", "NaN", "Infinity"];

/// Built-in functions that are called with any arguments.
pub(crate) const CALLED_FUNCTIONS: &[&str] = &[
    "parseInt",
    "parseFloat",
    "isNaN",
    "isFinite",
    "encodeURIComponent",
    "decodeURIComponent",
    "encodeURI",
    "decodeURI",
];

/// `String(e)`, `Number(e)`, `Boolean(e)`; also a `.map` / `.filter` callback.
pub(crate) const CONVERSIONS: &[&str] = &["String", "Number", "Boolean"];

/// The array methods that may take a conversion as their callback.
pub(crate) const CONVERSION_CALLBACK_METHODS: &[&str] = &["map", "filter"];

/// Built-in objects and their method forms.
pub(crate) const METHODS: &[(&str, &[(&str, Arity)])] = &[
    (
        "Promise",
        &[
            ("all", Arity::One),
            ("allSettled", Arity::One),
            ("race", Arity::One),
            ("any", Arity::One),
            ("resolve", Arity::One),
            ("reject", Arity::One),
        ],
    ),
    (
        "JSON",
        &[("stringify", Arity::Stringify), ("parse", Arity::One)],
    ),
    (
        "Object",
        &[
            ("keys", Arity::One),
            ("values", Arity::One),
            ("entries", Arity::One),
            ("fromEntries", Arity::One),
            ("assign", Arity::AtLeastOne),
            ("hasOwn", Arity::Two),
        ],
    ),
    (
        "Array",
        &[
            ("isArray", Arity::One),
            ("from", Arity::OneOrTwo),
            ("of", Arity::Any),
        ],
    ),
    (
        "Math",
        &[
            ("abs", Arity::Any),
            ("ceil", Arity::Any),
            ("floor", Arity::Any),
            ("round", Arity::Any),
            ("trunc", Arity::Any),
            ("sign", Arity::Any),
            ("min", Arity::Any),
            ("max", Arity::Any),
            ("pow", Arity::Any),
            ("sqrt", Arity::Any),
            ("cbrt", Arity::Any),
            ("log", Arity::Any),
            ("log2", Arity::Any),
            ("log10", Arity::Any),
            ("exp", Arity::Any),
            ("hypot", Arity::Any),
            ("random", Arity::Any),
        ],
    ),
    (
        "Number",
        &[
            ("isFinite", Arity::Any),
            ("isInteger", Arity::Any),
            ("isSafeInteger", Arity::Any),
            ("isNaN", Arity::Any),
            ("parseFloat", Arity::Any),
            ("parseInt", Arity::Any),
        ],
    ),
    (
        "Date",
        &[
            ("now", Arity::Zero),
            ("parse", Arity::One),
            ("UTC", Arity::Any),
        ],
    ),
    (
        "console",
        &[
            ("log", Arity::Any),
            ("info", Arity::Any),
            ("debug", Arity::Any),
            ("warn", Arity::Any),
            ("error", Arity::Any),
        ],
    ),
];

/// Built-in properties read as values.
pub(crate) const VALUE_MEMBERS: &[(&str, &[&str])] = &[
    ("Math", &["PI", "E"]),
    (
        "Number",
        &["MAX_SAFE_INTEGER", "MIN_SAFE_INTEGER", "EPSILON"],
    ),
];

/// `new X(…)` forms (G8).
pub(crate) const CONSTRUCTORS: &[(&str, Arity)] = &[
    ("Date", Arity::Any),
    ("Map", Arity::ZeroOrOne),
    ("Set", Arity::ZeroOrOne),
    ("Error", Arity::One),
];

/// Every built-in name of S2.
pub(crate) fn is_builtin(name: &str) -> bool {
    VALUE_NAMES.contains(&name)
        || CALLED_FUNCTIONS.contains(&name)
        || CONVERSIONS.contains(&name)
        || METHODS.iter().any(|(object, _)| *object == name)
        || CONSTRUCTORS.iter().any(|(object, _)| *object == name)
}

/// The arity of `object.method(…)`, when it is a form.
pub(crate) fn method_arity(object: &str, method: &str) -> Option<Arity> {
    METHODS
        .iter()
        .find(|(name, _)| *name == object)
        .and_then(|(_, methods)| methods.iter().find(|(name, _)| *name == method))
        .map(|(_, arity)| *arity)
}

/// Whether `object.member` is a value form.
pub(crate) fn is_value_member(object: &str, member: &str) -> bool {
    VALUE_MEMBERS
        .iter()
        .any(|(name, members)| *name == object && members.contains(&member))
}

/// The forms a built-in name may appear in, for messages.
pub(crate) fn forms(name: &str) -> String {
    if VALUE_NAMES.contains(&name) {
        return format!("`{name}` as a value");
    }
    if CALLED_FUNCTIONS.contains(&name) {
        return format!("`{name}(…)`");
    }
    let mut forms: Vec<String> = Vec::new();
    if CONVERSIONS.contains(&name) {
        forms.push(format!("`{name}(value)`"));
        forms.push(format!("`.map({name})`"));
    }
    if let Some((_, methods)) = METHODS.iter().find(|(object, _)| *object == name) {
        let listed: Vec<&str> = methods.iter().map(|(method, _)| *method).collect();
        forms.push(format!("`{name}.{}(…)`", listed.join("/")));
    }
    if let Some((_, members)) = VALUE_MEMBERS.iter().find(|(object, _)| *object == name) {
        forms.push(format!("`{name}.{}`", members.join("`, `{name}.")));
    }
    if let Some((_, arity)) = CONSTRUCTORS.iter().find(|(object, _)| *object == name) {
        forms.push(match arity {
            Arity::ZeroOrOne => format!("`new {name}()` or `new {name}(values)`"),
            Arity::One => format!("`new {name}(message)`"),
            _ => format!("`new {name}(…)`"),
        });
    }
    if name == "Error" {
        forms.push("`e instanceof Error`".to_string());
    }
    if name == "JSON" {
        return "`JSON.stringify(value)`, `JSON.stringify(value, null, 2)`, `JSON.parse(text)`"
            .to_string();
    }
    forms.join(", ")
}
