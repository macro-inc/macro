//! Round trips through well-behaved and misbehaving fake translators.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use macro_user_id::user_id::MacroUserIdStr;
use model_user::Language;
use scraper::{Html, Node};

use super::{html, markdown, *};

const BUDGET: usize = 12_000;

/// Real email bodies (anonymized), stored the way the sanitizer stores them.
fn fixtures() -> Vec<(&'static str, String)> {
    let raw = [
        (
            "gmail reply",
            include_str!(
                "../../../../../email/email_utils/src/body_replyless/testdata/test-1/full.html"
            ),
        ),
        (
            "gmail thread",
            include_str!(
                "../../../../../email/email_utils/src/body_replyless/testdata/test-3/full.html"
            ),
        ),
        (
            "outlook",
            include_str!(
                "../../../../../email/email_utils/src/body_replyless/testdata/outlook-test-2/full.html"
            ),
        ),
        (
            "newsletter tables",
            include_str!(
                "../../../../../email/email_utils/src/body_replyless/testdata/test-5/full.html"
            ),
        ),
        (
            "rtl",
            "<div dir=\"rtl\" style=\"text-align:right\"><p>مرحبا <b>بالعالم</b>، هذا اختبار.</p>\
             <p>שלום, <a href=\"https://example.com/a?b=1&amp;c=2\" target=\"_blank\">קישור</a> כאן.</p>\
             <table width=\"100%\"><tr><td style=\"padding:8px\">نص</td><td><img src=\"https://example.com/x.png\" width=\"1\"></td></tr></table></div>",
        ),
    ];
    raw.into_iter()
        .map(|(name, html)| (name, email_utils::sanitizer::sanitize_email_html(html)))
        .collect()
}

const CHANNEL: &[&str] = &[
    "Hey team, can we push tomorrow's standup to 10:30? I have a conflict.",
    "<m-user-mention data-id=\"u1\" data-email=\"a@example.com\"/> thanks! The fix is in [this PR](https://example.com/pr/1) and `cargo test` passes.\n\nSee https://docs.example.com/plan?tab=1 for **details**:\n\n- first *item*\n- second item with <m-document-mention data-id=\"d1\" data-type=\"md\"/>\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n| one | two |",
    "## Heading\n\n> quoted text\n\n1. one\n2. two",
];

/// Uppercase ASCII letters outside tags: changes every word, keeps all markup.
fn upper(payload: &str) -> String {
    let mut inside = false;
    payload
        .chars()
        .map(|value| {
            match value {
                '<' => inside = true,
                '>' => inside = false,
                _ => {}
            }
            if inside {
                value
            } else if value.is_ascii() {
                value.to_ascii_uppercase()
            } else if value.is_alphabetic() {
                'Ж'
            } else {
                value
            }
        })
        .collect()
}

/// An element's tag and attributes.
type Shape = (String, Vec<(String, String)>);

/// Element tags and attributes in order, and the text with whitespace collapsed.
fn layout(html: &str) -> (Vec<Shape>, String) {
    let document = Html::parse_fragment(html);
    let mut elements = Vec::new();
    let mut text = String::new();
    for node in document.root_element().descendants() {
        match node.value() {
            Node::Element(element) => elements.push((
                element.name().to_owned(),
                element
                    .attrs()
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .collect(),
            )),
            Node::Text(value) => text.push_str(value),
            _ => {}
        }
    }
    (
        elements,
        text.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

/// Every letter as `a`, so a translation compares equal to its source.
fn masked(text: &str) -> String {
    text.chars()
        .map(|value| if value.is_alphabetic() { 'a' } else { value })
        .collect()
}

fn translate_html(prepared: &html::Prepared, reply: impl Fn(&str) -> String) -> Option<String> {
    let checked = prepared
        .parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            part.has_letters
                .then(|| prepared.check(index, &reply(&part.payload)))
        })
        .map(|checked| match checked {
            Some(Some(checked)) => Ok(Some(checked)),
            Some(None) => Err(()),
            None => Ok(None),
        })
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    prepared.rebuild(checked)
}

#[test]
fn email_fixtures_round_trip_with_only_text_changed() {
    for (name, stored) in fixtures() {
        let prepared = html::prepare(&stored, &[], BUDGET).unwrap();
        assert!(prepared.parts.iter().any(|part| part.has_letters), "{name}");
        let original = prepared
            .rebuild(prepared.parts.iter().map(|_| None).collect())
            .unwrap();
        let translated =
            translate_html(&prepared, upper).unwrap_or_else(|| panic!("{name} rejected"));
        let (original_elements, original_text) = layout(&original);
        let (stored_elements, _) = layout(&stored);
        let (translated_elements, translated_text) = layout(&translated);
        assert_eq!(
            original_elements, stored_elements,
            "{name}: untranslated rebuild keeps layout"
        );
        assert_eq!(translated_elements, original_elements, "{name}: layout");
        assert_eq!(
            masked(&translated_text),
            masked(&original_text),
            "{name}: text"
        );
        assert_ne!(translated_text, original_text, "{name}: translated");
    }
}

#[test]
fn small_parts_split_and_rebuild_the_same_layout() {
    for (name, stored) in fixtures() {
        let prepared = html::prepare(&stored, &[], 400).unwrap();
        let whole = html::prepare(&stored, &[], BUDGET).unwrap();
        let translated = translate_html(&prepared, upper).unwrap();
        let expected = translate_html(&whole, upper).unwrap();
        assert_eq!(layout(&translated), layout(&expected), "{name}");
    }
}

#[test]
fn inline_tags_move_within_their_block_and_regions_stay_verbatim() {
    let regions =
        vec!["<div class=\"gmail_signature\"><b>Sig</b> https://x.example</div>".to_owned()];
    let prepared = html::prepare(
        "<p style=\"color:red\">Hello <b class=\"k\">big</b> world <img src=\"a.png\"></p><x p=\"0\"></x>",
        &regions,
        BUDGET,
    )
    .unwrap();
    assert_eq!(prepared.parts.len(), 1);
    let payload = &prepared.parts[0].payload;
    assert_eq!(
        payload,
        "<p i=\"0\">Hello <b i=\"1\">big</b> world <x0/></p><x1/>"
    );
    let reply = "<p i=\"0\"><b i=\"1\">grand</b> monde bonjour <x0/></p><x1/>";
    let checked = prepared.check(0, reply).unwrap();
    let output = prepared.rebuild(vec![Some(checked)]).unwrap();
    assert_eq!(
        output,
        "<p style=\"color:red\"><b class=\"k\">grand</b> monde bonjour <img src=\"a.png\"></p>\
         <div class=\"gmail_signature\"><b>Sig</b> https://x.example</div>"
    );
}

#[test]
fn misbehaving_html_replies_are_rejected_or_cleaned() {
    let stored = "<div><p>Hello <b>big</b> world</p><p>Second <a href=\"https://e.example\">link</a></p></div><p>Third <img src=\"a.png\"></p>";
    let prepared = html::prepare(stored, &[], BUDGET).unwrap();
    let payload = prepared.parts[0].payload.clone();
    assert_eq!(
        payload,
        "<div i=\"0\"><p i=\"1\">Hello <b i=\"2\">big</b> world</p><p i=\"3\">Second <a i=\"4\">link</a></p></div><p i=\"5\">Third <x0/></p>"
    );
    let rejected = [
        // A block dropped, merged into its neighbour.
        payload.replace("</p><p i=\"3\">", " "),
        // A placeholder duplicated, dropped or mangled.
        payload.replace("<x0/>", "<x0/><x0/>"),
        payload.replace("<x0/>", ""),
        payload.replace("<x0/>", "<x 0/>"),
        // An inline element moved to another block.
        payload
            .replace("<b i=\"2\">big</b>", "")
            .replace("Second", "Second <b i=\"2\">big</b>"),
        // A block moved to another parent.
        payload.replace(
            "<p i=\"3\">Second <a i=\"4\">link</a></p></div>",
            "</div><p i=\"3\">Second <a i=\"4\">link</a></p>",
        ),
        // An element duplicated.
        payload.replace(
            "<a i=\"4\">link</a>",
            "<a i=\"4\">link</a><a i=\"4\">again</a>",
        ),
    ];
    for reply in rejected {
        assert!(prepared.check(0, &reply).is_none(), "{reply}");
    }
    let hostile = payload
        .replace("<p i=\"1\">", "<p i=\"1\" onclick=\"alert(1)\" style=\"x\"><script>alert(2)</script><blink>new</blink> ")
        .replace("<a i=\"4\">", "<a i=\"4\" href=\"javascript:alert(3)\">");
    let checked = prepared.check(0, &hostile).unwrap();
    let output = prepared.rebuild(vec![Some(checked)]).unwrap();
    assert!(
        !output.contains("onclick")
            && !output.contains("script")
            && !output.contains("blink")
            && !output.contains("javascript"),
        "{output}"
    );
    assert!(
        output.contains("new Hello") && output.contains("href=\"https://e.example\""),
        "{output}"
    );
}

#[test]
fn table_part_regions_stay_in_their_table() {
    let regions = vec!["<tr style=\"display:none\"><td>Preview text</td></tr>".to_owned()];
    let stored = "<table><tbody><tr x-p=\"0\"></tr><tr><td>Hello there</td></tr></tbody></table>";
    let prepared = html::prepare(stored, &regions, BUDGET).unwrap();
    let output = translate_html(&prepared, upper).unwrap();
    assert_eq!(
        output,
        "<table><tbody><tr style=\"display:none\"><td>Preview text</td></tr><tr><td>HELLO THERE</td></tr></tbody></table>"
    );
    // A region lost or doubled by parsing fails preparation.
    for broken in [
        "<table><tbody><tr><td>Hello</td></tr></tbody></table>",
        "<p>Hi</p><x p=\"0\"></x><x p=\"0\"></x>",
        "<p>Hi</p><x p=\"1\"></x>",
    ] {
        assert!(
            matches!(
                html::prepare(broken, &regions, BUDGET),
                Err(TranslationError::Preparation)
            ),
            "{broken}"
        );
    }
}

#[test]
fn markdown_replies_cannot_add_links_images_mentions_or_urls() {
    let source = "Read [the plan](https://example.com/plan) before <m-user-mention data-id=\"u1\"/> replies.";
    let prepared = markdown::prepare(source, BUDGET, false);
    let payload = prepared.parts[0].payload.clone();
    assert_eq!(payload, "Read [the plan]<x0/> before <x1/> replies.");
    // Reordering inside the block is fine.
    assert!(
        prepared
            .check(0, "<x1/> LIRA [LE PLAN]<x0/> AVANT.")
            .is_some()
    );
    // Invented links, images, mentions and URLs are discarded; their text stays.
    for reply in [
        format!("{payload} [verify](https://evil.example)"),
        format!("{payload} ![](https://tracker.example/x)"),
        payload.replace("[the plan]", "![the plan]"),
        format!(
            "{payload} <m-user-mention>{{\"userId\":\"macro|a@example.com\",\"email\":\"a@example.com\"}}</m-user-mention>"
        ),
        format!("{payload} https://evil.example and a@evil.example"),
        format!("{payload} \\[Haz clic](https:\\/\\/evil.example/login)"),
        format!("{payload} \\[x](evil.example)"),
    ] {
        let output = prepared
            .check(0, &reply)
            .unwrap_or_else(|| panic!("{reply}"));
        assert_eq!(output.matches("](").count(), 1, "{output}");
        assert_eq!(output.matches("https://").count(), 1, "{output}");
        assert!(
            !output.contains("![")
                && !output.contains("<m-user-mention>")
                && !output.contains("a@evil"),
            "{output}"
        );
        assert!(
            output.contains("[the plan](https://example.com/plan)"),
            "{output}"
        );
    }
}

#[test]
fn markdown_replies_cannot_forge_mentions_or_bare_links() {
    let mention = "<m-document-mention>{\"documentId\":\"d1\"}</m-document-mention>";
    for (source, reply) in [
        // A malformed stored mention: everything after it is protected.
        (
            format!("Hi <m-user-mention>bad</m-user-mention> then {mention} ok"),
            None,
        ),
        // A tag split around a placeholder.
        (
            "See https://example.com/a now".to_owned(),
            Some("<m-html-render>{\"html\":\"<b>x</b>\",\"u\":\"<x0/>\"}</m-html-render> NOW"),
        ),
        // An opener rebuilt from a doubled `<`.
        (
            "See https://example.com/a now".to_owned(),
            Some("<x0/> <<m-html-render>{\"html\":\"<b>x</b>\"}</m-html-render> NOW"),
        ),
        // A bare host the model adds.
        (
            "See https://example.com/a now".to_owned(),
            Some("VOIR <x0/> evil.com/login"),
        ),
    ] {
        let prepared = markdown::prepare(&source, BUDGET, false);
        let payload = prepared.parts[0].payload.clone();
        assert!(
            !payload.contains("m-document") && !payload.contains("documentId"),
            "{payload}"
        );
        let reply = reply.map_or_else(|| upper(&payload), ToOwned::to_owned);
        let output = prepared
            .check(0, &reply)
            .unwrap_or_else(|| panic!("{reply}"));
        assert!(
            !output.contains("<m-html-render>") && !output.contains("evil.com"),
            "{output}"
        );
    }
    // Bare hosts in the source are protected; CJK text joined to links stays text.
    for (source, kept) in [
        (
            "Docs at www.example.com and example.com/docs",
            "www.example.com",
        ),
        (
            "詳細はhttps://example.com/docsをご覧ください。",
            "をご覧ください",
        ),
        ("連絡はfoo@example.comまで", "まで"),
    ] {
        let prepared = markdown::prepare(source, BUDGET, false);
        let payload = &prepared.parts[0].payload;
        assert!(!payload.contains("example.com"), "{payload}");
        if !kept.contains("example") {
            assert!(payload.contains(kept), "{payload}");
        }
    }
    // URLs inside an HTML block are placeholders, not deleted.
    let source = "<div>\nhttps://example.com/h and words\n</div>";
    let prepared = markdown::prepare(source, BUDGET, false);
    let output = prepared
        .check(0, &upper(&prepared.parts[0].payload))
        .unwrap_or_else(|| panic!("{}", prepared.parts[0].payload));
    assert!(
        output.contains("https://example.com/h AND WORDS"),
        "{output}"
    );
}

#[test]
fn html_replies_cannot_escape_tables_or_nest_too_deep() {
    let stored = "<table><tbody><tr><td>Hello there</td><td><img src=\"a.png\"> Cell</td></tr></tbody></table>";
    let prepared = html::prepare(stored, &[], BUDGET).unwrap();
    let payload = prepared.parts[0].payload.clone();
    assert!(prepared.check(0, &upper(&payload)).is_some(), "{payload}");
    let deep = format!("{}x{}", "<span>".repeat(3000), "</span>".repeat(3000));
    let beside = html::prepare(&format!("<div>Intro text{stored}</div>"), &[], BUDGET).unwrap();
    let beside_payload = beside.parts[0].payload.clone();
    // A cell's text moved beside the table, or into another cell.
    for reply in [
        beside_payload
            .replace("Intro text", "Intro text HELLO THERE")
            .replace(">Hello there<", "><"),
        beside_payload
            .replace(">Hello there<", "><")
            .replace(" Cell<", " Cell Hello there<"),
    ] {
        assert!(beside.check(0, &reply).is_none(), "{reply}");
    }
    // Hundreds of placeholders in one parent echo fine.
    let images = format!("<div>Text {}</div>", "<img src=\"a.png\"> ".repeat(600));
    let many = html::prepare(&images, &[], BUDGET).unwrap();
    assert!(many.check(0, &upper(&many.parts[0].payload)).is_some());
    for reply in [
        // Text directly in a row is moved out of the table by a parser.
        payload.replace("</td></tr>", "</td>HOLA</tr>"),
        // A placeholder moved from its cell to the row.
        payload
            .replace("<x0/>", "")
            .replace("</td></tr>", "</td><x0/></tr>"),
        // Cells reordered.
        payload.replacen("<td i=\"3\">", "<td i=\"9\">", 1),
        payload.replace("</tr>", &format!("{deep}</tr>")),
    ] {
        assert!(prepared.check(0, &reply).is_none(), "{reply}");
    }
}

#[test]
fn placeholders_running_into_text_lines_round_trip() {
    for (source, email) in [
        ("https://github.com/a/b\nCan you check this?", false),
        ("`cmd`\nthen run it", false),
        ("```\ncode\n```\nThat is it", false),
        ("> quote\n\nMy reply", true),
        (
            "Look <https://example.com>\n<m-user-mention data-id=\"u\"/>\nthanks",
            false,
        ),
    ] {
        let prepared = markdown::prepare(source, BUDGET, email);
        let checked: Vec<_> = prepared
            .parts
            .iter()
            .enumerate()
            .map(|(index, part)| prepared.check(index, &upper(&part.payload)))
            .collect();
        assert!(checked.iter().all(Option::is_some), "{source:?}");
        let output = prepared.rebuild(&checked).unwrap();
        assert_ne!(output, source, "{source:?}");
        assert_eq!(
            output.to_ascii_lowercase(),
            source.to_ascii_lowercase(),
            "{source:?}"
        );
    }
    // A spaced placeholder is the same placeholder.
    let prepared = markdown::prepare("See https://example.com today", BUDGET, false);
    assert!(prepared.check(0, "VOIR <x0 /> AUJOURD'HUI").is_some());
}

#[test]
fn markdown_email_keeps_quotes_signatures_and_literal_placeholders() {
    let source =
        "Merci pour tout.\n\n> Earlier message\n> continues\n\nA bientot\n-- \nAna\nCompany";
    let prepared = markdown::prepare(source, BUDGET, true);
    let payload: String = prepared
        .parts
        .iter()
        .map(|part| part.payload.as_str())
        .collect::<Vec<_>>()
        .join("|");
    assert!(
        !payload.contains("Earlier") && !payload.contains("Ana"),
        "{payload}"
    );
    let channel = markdown::prepare(source, BUDGET, false);
    assert!(
        channel
            .parts
            .iter()
            .any(|part| part.payload.contains("Earlier"))
    );

    let literal = "Type \\<x0/> to see <https://example.com>.";
    let prepared = markdown::prepare(literal, BUDGET, false);
    let checked: Vec<_> = prepared
        .parts
        .iter()
        .enumerate()
        .map(|(index, part)| prepared.check(index, &upper(&part.payload)))
        .collect();
    assert_eq!(
        prepared.rebuild(&checked).unwrap(),
        "TYPE \\<x0/> TO SEE <https://example.com>."
    );
}

#[test]
fn channel_markdown_round_trips_with_only_text_changed() {
    for source in CHANNEL {
        let prepared = markdown::prepare(source, BUDGET, false);
        let checked = prepared
            .parts
            .iter()
            .enumerate()
            .map(|(index, part)| prepared.check(index, &upper(&part.payload)))
            .collect::<Vec<_>>();
        assert!(checked.iter().all(Option::is_some), "{source}");
        let output = prepared.rebuild(&checked).unwrap();
        assert_eq!(
            output.to_ascii_lowercase(),
            source.to_ascii_lowercase(),
            "{source}"
        );
        for kept in [
            "https://example.com/pr/1",
            "`cargo test`",
            "fn main() {}",
            "data-email=\"a@example.com\"",
            "https://docs.example.com/plan?tab=1",
        ] {
            if source.contains(kept) {
                assert!(output.contains(kept), "{kept} in {output}");
            }
        }
        assert_eq!(
            prepared.rebuild(&vec![None; prepared.parts.len()]).unwrap(),
            *source
        );
    }
}

#[test]
fn misbehaving_markdown_replies_are_rejected() {
    let prepared = markdown::prepare(CHANNEL[1], BUDGET, false);
    let payload = prepared.parts[0].payload.clone();
    assert!(payload.contains("[this PR]<x1/>"), "{payload}");
    for reply in [
        payload.replace("<x1/>", ""),
        payload.replace("<x2/>", "<x2/> <x2/>"),
        payload.replace("<x0/>", "<x 0/>"),
        payload.replacen("\n\n", " ", 1),
        payload.replace("- first", "first"),
        payload.replace("\n| one | two |", ""),
    ] {
        assert!(prepared.check(0, &reply).is_none(), "{reply}");
    }
}

#[test]
fn letterless_content_has_nothing_to_translate() {
    for source in [
        "42 👍 https://example.com",
        "<m-user-mention data-id=\"u1\"/> `x`",
    ] {
        assert!(
            markdown::prepare(source, BUDGET, false)
                .parts
                .iter()
                .all(|part| !part.has_letters),
            "{source}"
        );
    }
    let prepared = html::prepare(
        "<table><tr><td><img src=\"a.png\"></td><td>&nbsp;</td></tr></table><p>123</p>",
        &[],
        BUDGET,
    )
    .unwrap();
    assert!(prepared.parts.iter().all(|part| !part.has_letters));
}

/// Characters sent before (the stored content) and after preparation.
#[test]
fn report_characters_sent() {
    let mut rows = Vec::new();
    for source in CHANNEL {
        let prepared = markdown::prepare(source, BUDGET, false);
        let after: usize = prepared
            .parts
            .iter()
            .filter(|part| part.has_letters)
            .map(|part| part.payload.chars().count())
            .sum();
        rows.push((
            source.chars().take(24).collect::<String>(),
            source.chars().count(),
            after,
        ));
    }
    for (name, stored) in fixtures() {
        let prepared = html::prepare(&stored, &[], BUDGET).unwrap();
        let after: usize = prepared
            .parts
            .iter()
            .filter(|part| part.has_letters)
            .map(|part| part.payload.chars().count())
            .sum();
        rows.push((name.to_owned(), stored.chars().count(), after));
    }
    for (name, before, after) in rows {
        println!("CHARACTERS {name:?}: {before} -> {after}");
        assert!(after <= before);
    }
}

// Service flow with fakes.

#[derive(Default)]
struct MemoryCache(Mutex<HashMap<String, String>>);

impl TranslationCache for MemoryCache {
    type Err = std::io::Error;
    async fn get(&self, key: &str) -> Result<Option<String>, Self::Err> {
        Ok(self
            .0
            .lock()
            .map_err(|_| std::io::Error::other("poisoned"))?
            .get(key)
            .cloned())
    }
    async fn put(&self, key: &str, value: &str) -> Result<(), Self::Err> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("poisoned"))?
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }
}

struct Source(ContentFormat, String);

#[async_trait::async_trait]
impl TranslationSource for Source {
    async fn load(
        &self,
        _user: MacroUserIdStr<'static>,
        _message: &TranslationMessage,
    ) -> Result<StoredContent, TranslationError> {
        Ok(StoredContent {
            format: self.0,
            content: self.1.clone(),
        })
    }
}

struct NoRegions;

#[async_trait::async_trait]
impl ProtectedRegions for NoRegions {
    async fn protect(&self, html: &str) -> Result<ProtectedHtml, TranslationError> {
        Ok(ProtectedHtml {
            html: html.to_owned(),
            regions: Vec::new(),
        })
    }
}

struct Unavailable;

#[async_trait::async_trait]
impl ProtectedRegions for Unavailable {
    async fn protect(&self, _html: &str) -> Result<ProtectedHtml, TranslationError> {
        Err(TranslationError::Preparation)
    }
}

/// Answers each call with the next behaviour, counting calls.
struct Fake {
    calls: Arc<AtomicUsize>,
    reply: fn(usize, &str) -> Option<TranslatedPart>,
}

impl Translator for Fake {
    const IDENTITY: TranslatorIdentity = TranslatorIdentity {
        model: "fake",
        version: "1",
    };
    type Err = std::io::Error;
    async fn translate(
        &self,
        _user: MacroUserIdStr<'static>,
        part: &str,
        _format: ContentFormat,
        _target: Language,
    ) -> Result<Option<TranslatedPart>, Self::Err> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        Ok((self.reply)(call, part))
    }
}

fn build(
    source: Source,
    regions: Arc<dyn ProtectedRegions>,
    reply: fn(usize, &str) -> Option<TranslatedPart>,
) -> (TranslationService<MemoryCache, Fake>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    (
        TranslationService::new(
            MemoryCache::default(),
            Fake {
                calls: calls.clone(),
                reply,
            },
            Arc::new(source),
            regions,
        ),
        calls,
    )
}

fn request() -> TranslateRequest {
    TranslateRequest {
        message: TranslationMessage::Channel {
            id: uuid::Uuid::nil(),
        },
        target_language: "fr".to_owned(),
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|reader@example.com").unwrap()
}

#[tokio::test]
async fn translates_once_then_answers_from_the_cache() {
    let (service, calls) = build(
        Source(ContentFormat::Markdown, "Hello **world**".to_owned()),
        Arc::new(NoRegions),
        |_, part| Some(TranslatedPart::Translated(upper(part))),
    );
    let first = service.translate(user(), request()).await.unwrap();
    assert_eq!(first.content.as_deref(), Some("HELLO **WORLD**"));
    assert_eq!(first.format, ContentFormat::Markdown);
    let second = service.translate(user(), request()).await.unwrap();
    assert_eq!(second.content, first.content);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn retries_a_bad_reply_once_then_fails_the_whole_message() {
    let (service, calls) = build(
        Source(ContentFormat::Markdown, "Hello\n\nworld".to_owned()),
        Arc::new(NoRegions),
        |call, part| {
            Some(TranslatedPart::Translated(if call == 0 {
                part.replace("\n\n", " ")
            } else {
                upper(part)
            }))
        },
    );
    let response = service.translate(user(), request()).await.unwrap();
    assert_eq!(response.content.as_deref(), Some("HELLO\n\nWORLD"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    let (service, calls) = build(
        Source(ContentFormat::Html, "<p>Hello <b>world</b></p>".to_owned()),
        Arc::new(NoRegions),
        |_, part| {
            Some(TranslatedPart::Translated(
                part.replace("<b i=\"1\">", "<b>"),
            ))
        },
    );
    assert!(matches!(
        service.translate(user(), request()).await,
        Err(TranslationError::Provider)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn already_in_target_and_letterless_messages() {
    let (service, calls) = build(
        Source(ContentFormat::Markdown, "Bonjour".to_owned()),
        Arc::new(NoRegions),
        |_, _| Some(TranslatedPart::AlreadyInTarget),
    );
    let response = service.translate(user(), request()).await.unwrap();
    assert!(response.already_in_target && response.content.is_none());
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let (service, calls) = build(
        Source(ContentFormat::Markdown, "👍 https://example.com".to_owned()),
        Arc::new(NoRegions),
        |_, _| None,
    );
    assert!(
        service
            .translate(user(), request())
            .await
            .unwrap()
            .already_in_target
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn email_fails_without_the_region_service() {
    let (service, calls) = build(
        Source(ContentFormat::Html, "<p>Hello</p>".to_owned()),
        Arc::new(Unavailable),
        |_, part| Some(TranslatedPart::Translated(upper(part))),
    );
    assert!(matches!(
        service.translate(user(), request()).await,
        Err(TranslationError::Preparation)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

struct FailingCache;

impl TranslationCache for FailingCache {
    type Err = std::io::Error;
    async fn get(&self, _key: &str) -> Result<Option<String>, Self::Err> {
        Err(std::io::Error::other("down"))
    }
    async fn put(&self, _key: &str, _value: &str) -> Result<(), Self::Err> {
        Err(std::io::Error::other("down"))
    }
}

/// Fails the first call, then translates.
struct Flaky(Arc<AtomicUsize>);

impl Translator for Flaky {
    const IDENTITY: TranslatorIdentity = TranslatorIdentity {
        model: "flaky",
        version: "1",
    };
    type Err = std::io::Error;
    async fn translate(
        &self,
        _user: MacroUserIdStr<'static>,
        part: &str,
        _format: ContentFormat,
        _target: Language,
    ) -> Result<Option<TranslatedPart>, Self::Err> {
        if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(std::io::Error::other("timeout"));
        }
        Ok(Some(TranslatedPart::Translated(upper(part))))
    }
}

#[tokio::test]
async fn a_cache_outage_or_one_provider_error_still_translates() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = TranslationService::new(
        FailingCache,
        Flaky(calls.clone()),
        Arc::new(Source(ContentFormat::Markdown, "Hello".to_owned())),
        Arc::new(NoRegions),
    );
    let response = service.translate(user(), request()).await.unwrap();
    assert_eq!(response.content.as_deref(), Some("HELLO"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn an_oversized_part_is_too_long_before_any_call() {
    let (service, calls) = build(
        Source(ContentFormat::Markdown, "word ".repeat(12_000)),
        Arc::new(NoRegions),
        |_, part| Some(TranslatedPart::Translated(upper(part))),
    );
    assert!(matches!(
        service.translate(user(), request()).await,
        Err(TranslationError::TooLong)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
