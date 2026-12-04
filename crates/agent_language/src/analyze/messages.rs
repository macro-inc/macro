//! Words for diagnostics: kinds described the way an agent reads them, source
//! quotes, and member lists.

use crate::kinds::Kind;
use crate::table::{KindTable, Member};

/// The longest source excerpt quoted in a message.
const MAX_QUOTE: usize = 60;

/// How many members an E-NOMEMBER message lists before "…".
const MEMBERS_LISTED: usize = 7;

/// Source text for a message: one line, at most [`MAX_QUOTE`] characters.
pub(super) fn quote(text: &str) -> String {
    let one_line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");

    if one_line.chars().count() <= MAX_QUOTE {
        return one_line;
    }

    let mut short: String = one_line.chars().take(MAX_QUOTE - 1).collect();
    short.push('…');
    short
}

/// Whether a receiver is a class (`Task`, `Document.access`) rather than the
/// root or a namespace (`macro`, `tasks`, `calendar.booking`).
fn is_class(receiver: &str) -> bool {
    receiver
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
}

/// "a" or "an" before a word.
fn article(word: &str) -> &'static str {
    let vowel = word
        .chars()
        .next()
        .is_some_and(|first| "AEIOUaeiou".contains(first));

    if vowel { "an" } else { "a" }
}

/// One receiver as a noun: "a Task", "`tasks`".
pub(super) fn receiver_noun(receiver: &str) -> String {
    if is_class(receiver) {
        format!("{} {receiver}", article(receiver))
    } else {
        format!("`{receiver}`")
    }
}

/// A set of receivers as a noun: "a Task", "a Task or Document".
pub(super) fn receivers_noun<'r>(receivers: impl IntoIterator<Item = &'r str>) -> String {
    let names: Vec<&str> = receivers.into_iter().collect();

    match names.as_slice() {
        [one] => receiver_noun(one),
        [first, ..] if names.iter().all(|name| is_class(name)) => {
            format!("{} {}", article(first), names.join(" or "))
        }
        _ => names
            .iter()
            .map(|name| receiver_noun(name))
            .collect::<Vec<_>>()
            .join(" or "),
    }
}

/// A kind as a noun: "a Task", "plain data", "a list of Tasks".
pub(super) fn describe(kind: &Kind) -> String {
    match kind {
        Kind::Nil => "`null`".to_string(),
        Kind::Data | Kind::Num | Kind::Empty => "plain data".to_string(),
        Kind::Raw => "a value that may be a built-in method".to_string(),
        Kind::Unknown => "a caught value".to_string(),
        Kind::Opaque => "an SDK value that can only be passed back to the SDK".to_string(),
        Kind::Obj(receivers) => receivers_noun(receivers.iter().map(AsRef::as_ref)),
        Kind::List(element) => match element.as_ref() {
            Kind::Obj(receivers) if receivers.len() == 1 => {
                let names: Vec<&str> = receivers.iter().map(AsRef::as_ref).collect();
                format!("a list of {}s", names.join(""))
            }
            other => format!("a list of {}", describe_plural(other)),
        },
        Kind::Tuple(_) => "an array holding SDK objects".to_string(),
        Kind::Record(_) => "an object holding SDK objects".to_string(),
        Kind::Promise(_) => "a promise".to_string(),
        Kind::Stream(_) => "a stream".to_string(),
    }
}

/// A kind as the element of a list: "Tasks or Documents", "promises".
fn describe_plural(kind: &Kind) -> String {
    match kind {
        Kind::Obj(receivers) => receivers
            .iter()
            .map(|receiver| format!("{receiver}s"))
            .collect::<Vec<_>>()
            .join(" or "),
        Kind::List(_) => "lists".to_string(),
        Kind::Tuple(_) => "arrays".to_string(),
        Kind::Record(_) => "objects holding SDK objects".to_string(),
        Kind::Promise(_) => "promises".to_string(),
        Kind::Stream(_) => "streams".to_string(),
        Kind::Unknown => "caught values".to_string(),
        Kind::Opaque => "opaque SDK values".to_string(),
        _ => "plain data".to_string(),
    }
}

/// The usable members of the receivers, for E-NOMEMBER's `write` line, and
/// the closest name to `wanted`.
pub(super) fn member_list(table: &KindTable, receivers: &[&str], wanted: &str) -> String {
    let mut names: Vec<&str> = Vec::new();

    for receiver in receivers {
        let Some(entry) = table.receiver(receiver) else {
            continue;
        };

        for (name, member) in &entry.members {
            if *member != Member::Hidden && !names.contains(&name.as_str()) {
                names.push(name.as_str());
            }
        }
    }

    let noun = receivers_noun(receivers.iter().copied());
    let shown: Vec<&str> = names.iter().copied().take(MEMBERS_LISTED).collect();
    let more = if names.len() > MEMBERS_LISTED {
        ", …"
    } else {
        ""
    };
    let docs = receivers.first().copied().unwrap_or("");

    let mut line = format!(
        "{noun} has: {}{more} (ReadCodeDocs \"{docs}\" for all)",
        shown.join(", ")
    );

    if let Some(closest) = closest_name(&names, wanted) {
        line.push_str(&format!(". Did you mean `{closest}`?"));
    }

    line
}

/// The name closest to `wanted` by edit distance, if any is close.
fn closest_name<'n>(names: &[&'n str], wanted: &str) -> Option<&'n str> {
    let limit = (wanted.len() / 3).max(1);

    names
        .iter()
        .map(|name| {
            (
                edit_distance(&name.to_ascii_lowercase(), &wanted.to_ascii_lowercase()),
                *name,
            )
        })
        .filter(|(distance, _)| *distance <= limit)
        .min()
        .map(|(_, name)| name)
}

/// Levenshtein distance over bytes (names are ASCII).
fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<u8> = right.bytes().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();

    for (i, left_byte) in left.bytes().enumerate() {
        let mut current = Vec::with_capacity(right.len() + 1);
        current.push(i + 1);

        for (j, right_byte) in right.iter().enumerate() {
            let substitute =
                previous.get(j).copied().unwrap_or(0) + usize::from(left_byte != *right_byte);
            let delete = previous.get(j + 1).copied().unwrap_or(0) + 1;
            let insert = current.get(j).copied().unwrap_or(0) + 1;
            current.push(substitute.min(delete).min(insert));
        }

        previous = current;
    }

    previous.last().copied().unwrap_or(0)
}

/// The value kinds a prototype list names, for E-RAW: "strings and arrays".
pub(super) fn prototype_nouns(prototypes: &[&str]) -> String {
    const ORDER: [(&str, &str); 11] = [
        ("String", "strings"),
        ("Array", "arrays"),
        ("Map", "maps"),
        ("Set", "sets"),
        ("Date", "dates"),
        ("Number", "numbers"),
        ("Boolean", "booleans"),
        ("RegExp", "regular expressions"),
        ("Error", "errors"),
        ("Object", "objects"),
        ("Iterator", "iterators"),
    ];

    let nouns: Vec<&str> = ORDER
        .iter()
        .filter(|(prototype, _)| prototypes.contains(prototype))
        .map(|(_, noun)| *noun)
        .collect();

    match nouns.as_slice() {
        [] => "plain data values".to_string(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
