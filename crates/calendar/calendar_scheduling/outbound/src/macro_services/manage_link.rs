//! The line Macro writes into a booking's calendar event so its guest can
//! move or cancel it, in the language they booked in.
use model_user::Language;
use strum::IntoEnumIterator;
use uuid::Uuid;

/// The private link that opens a booking's receipt.
pub(super) fn manage_url(origin: &str, booking_id: Uuid, token: Uuid) -> String {
    format!(
        "{}/app/booking/{booking_id}#{token}",
        origin.trim_end_matches('/')
    )
}

/// The management line for `url`, in `language`, or English when the
/// booking's language is unknown.
pub(super) fn manage_line(language: Option<Language>, url: &str) -> String {
    let (label, separator) = label(language.unwrap_or(Language::English));
    format!("{label}{separator}{url}")
}

/// `description` with the label of its management line for `url` written in
/// `language`, or `None` when it needs no change: the line is already in
/// that language, or the host removed or reworded it, including quoting the
/// label inside a sentence of their own. The label starts a line, possibly
/// after an HTML tag, and the link may sit in an anchor after a non-breaking
/// space, as an HTML description holds them.
pub(super) fn relabel(description: &str, url: &str, language: Language) -> Option<String> {
    let (wanted, wanted_separator) = label(language);
    description.match_indices(url).find_map(|(at, _)| {
        let link_at = description[..at]
            .strip_suffix("<a href=\"")
            .map_or(at, str::len);
        let (label_end, space) = [" ", "&nbsp;", "\u{a0}"]
            .into_iter()
            .find_map(|space| {
                description[..link_at]
                    .strip_suffix(space)
                    .map(|before| (before.len(), space))
            })
            .unwrap_or((link_at, ""));
        let before = &description[..label_end];
        let (found, _) = Language::iter()
            .map(label)
            .filter(|(label, _)| before.strip_suffix(label).is_some_and(ends_a_line))
            .max_by_key(|(label, _)| label.len())?;
        if found == wanted {
            return None;
        }
        let separator = match (wanted_separator, space) {
            ("", _) => "",
            (_, "") => wanted_separator,
            (_, space) => space,
        };
        Some(format!(
            "{}{wanted}{separator}{}",
            &description[..label_end - found.len()],
            &description[link_at..]
        ))
    })
}

/// Whether the text after `before` starts a line: it follows the start of the
/// description, a line break, or a tag that breaks a line (`<p>`, `<div>`,
/// `<li>`, `<br>`, or one closing such a block), after any indentation. An
/// inline tag such as `</b>` or a `>` in the text continues the line.
fn ends_a_line(before: &str) -> bool {
    let before = before.trim_end_matches([' ', '\t', '\u{a0}']);
    if before.is_empty() || before.ends_with(['\n', '\r']) {
        return true;
    }
    let Some(tag) = before
        .strip_suffix('>')
        .and_then(|before| before.rsplit_once('<'))
        .map(|(_, tag)| tag)
    else {
        return false;
    };
    let name = tag
        .trim_start_matches('/')
        .split(|c: char| !c.is_ascii_alphanumeric())
        .next()
        .unwrap_or_default();
    ["p", "div", "li", "br"]
        .iter()
        .any(|block| name.eq_ignore_ascii_case(block))
}

/// The label in `language` and what separates it from the link.
fn label(language: Language) -> (&'static str, &'static str) {
    match language {
        Language::English => ("Manage this booking:", " "),
        Language::German => ("Diese Buchung verwalten:", " "),
        Language::French => ("Gérer cette réservation :", " "),
        Language::Spanish => ("Gestionar esta reserva:", " "),
        Language::Italian => ("Gestisci questa prenotazione:", " "),
        Language::Dutch => ("Deze boeking beheren:", " "),
        Language::PortuguesePortugal => ("Gerir esta marcação:", " "),
        Language::Swedish => ("Hantera den här bokningen:", " "),
        Language::Danish => ("Administrer denne booking:", " "),
        Language::NorwegianBokmal => ("Administrer denne bookingen:", " "),
        Language::Finnish => ("Hallitse tätä varausta:", " "),
        Language::Polish => ("Zarządzaj tą rezerwacją:", " "),
        Language::Russian => ("Управление этой записью:", " "),
        Language::Japanese => ("この予約を管理：", ""),
        Language::Korean => ("이 예약 관리:", " "),
        Language::ChineseSimplified => ("管理此预约：", ""),
        Language::ChineseTraditional => ("管理此預約：", ""),
        Language::Hindi => ("इस बुकिंग को प्रबंधित करें:", " "),
        Language::Indonesian => ("Kelola pemesanan ini:", " "),
        Language::Vietnamese => ("Quản lý lịch hẹn này:", " "),
        Language::Thai => ("จัดการการจองนี้:", " "),
    }
}

#[cfg(test)]
mod test;
