use super::*;

const URL: &str = "https://macro.com/app/booking/019a0000-0000-7000-8000-000000000001#4f2d8a3e-5b6c-4d7e-8f90-a1b2c3d4e5f6";
const OTHER: &str = "https://macro.com/app/booking/019a0000-0000-7000-8000-000000000002#0d1e2f30-4152-4637-8899-aabbccddeeff";

#[test]
fn the_line_is_written_in_the_language_or_in_english_when_unknown() {
    assert_eq!(
        manage_url("https://macro.com/", Uuid::from_u128(1), Uuid::from_u128(2)),
        "https://macro.com/app/booking/00000000-0000-0000-0000-000000000001#00000000-0000-0000-0000-000000000002"
    );
    assert_eq!(
        manage_line(None, URL),
        format!("Manage this booking: {URL}")
    );
    assert_eq!(
        manage_line(Some(Language::German), URL),
        format!("Diese Buchung verwalten: {URL}")
    );
    assert_eq!(
        manage_line(Some(Language::Japanese), URL),
        format!("この予約を管理：{URL}")
    );
}

#[test]
fn every_language_relabels_into_every_other() {
    for from in Language::iter() {
        for to in Language::iter() {
            let description = format!("Notes\n\n{}\n\nMore", manage_line(Some(from), URL));
            let expected =
                (from != to).then(|| format!("Notes\n\n{}\n\nMore", manage_line(Some(to), URL)));
            assert_eq!(
                relabel(&description, URL, to),
                expected,
                "{from:?} to {to:?}"
            );
        }
    }
}

#[test]
fn an_html_line_keeps_its_link_and_its_space() {
    let description =
        format!(r#"<p>Notes</p><p>Manage this booking:&nbsp;<a href="{URL}">{URL}</a></p>"#);
    assert_eq!(
        relabel(&description, URL, Language::French),
        Some(format!(
            r#"<p>Notes</p><p>Gérer cette réservation :&nbsp;<a href="{URL}">{URL}</a></p>"#
        ))
    );
    assert_eq!(
        relabel(&description, URL, Language::ChineseSimplified),
        Some(format!(
            r#"<p>Notes</p><p>管理此预约：<a href="{URL}">{URL}</a></p>"#
        ))
    );
    let chinese = format!(r#"<p>管理此预约：<a href="{URL}">{URL}</a></p>"#);
    assert_eq!(
        relabel(&chinese, URL, Language::English),
        Some(format!(
            r#"<p>Manage this booking: <a href="{URL}">{URL}</a></p>"#
        ))
    );
}

#[test]
fn a_line_after_a_block_tag_is_relabeled() {
    for html in [
        format!("<div>Notes<br>\r\n<br>\r\nManage this booking: {URL}</div>"),
        format!(r#"<p>Notes</p><p class="MsoNormal">Manage this booking: {URL}</p>"#),
        format!(r#"Notes<BR/>Manage this booking: {URL}"#),
    ] {
        assert_eq!(
            relabel(&html, URL, Language::Dutch),
            Some(html.replace("Manage this booking:", "Deze boeking beheren:")),
            "{html}"
        );
    }
}

#[test]
fn an_indented_line_keeps_its_indentation() {
    assert_eq!(
        relabel(
            &format!("Notes\r\n  Manage this booking: {URL}"),
            URL,
            Language::Italian
        ),
        Some(format!("Notes\r\n  Gestisci questa prenotazione: {URL}"))
    );
}

#[test]
fn a_line_the_host_removed_or_reworded_is_left_alone() {
    assert_eq!(relabel("Notes only", URL, Language::German), None);
    assert_eq!(
        relabel(&format!("Reschedule here: {URL}"), URL, Language::German),
        None
    );
    assert_eq!(
        relabel(
            &format!("Do not use Manage this booking: {URL}"),
            URL,
            Language::German
        ),
        None
    );
    assert_eq!(
        relabel(
            &format!("Go to Settings > Manage this booking: {URL}"),
            URL,
            Language::German
        ),
        None
    );
    assert_eq!(
        relabel(
            &format!(
                r#"<p>Do not use the <b>old</b> Manage this booking: <a href="{URL}">{URL}</a></p>"#
            ),
            URL,
            Language::German
        ),
        None
    );
    assert_eq!(
        relabel(
            &format!("Manage this booking: {OTHER}"),
            URL,
            Language::German
        ),
        None
    );
}
