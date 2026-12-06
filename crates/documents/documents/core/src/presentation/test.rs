use super::*;
use entity_access_core::models::{Entity, EntityPermission, EntityType, RequiredPermission};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel;
use pptx_engine::inspect::ShapeKindName;
use std::sync::Mutex;

const DOCUMENT: &str = "019fd3b9-3c6c-7c05-89c2-a27f01218140";
const DECK: &[u8] = include_bytes!(
    "../../../../../engines/pptx_engine/tests/corpus/generated/tables-financial-statement.pptx"
);
/// A deck with sections and slide-number and date fields.
const SECTIONED: &[u8] =
    include_bytes!("../../../../../engines/pptx_engine/tests/corpus/generated/slide-features.pptx");

fn receipt<T: RequiredPermission>(access_level: AccessLevel) -> EntityAccessReceipt<T> {
    EntityAccessReceipt::try_new_authenticated_user(
        MacroUserIdStr::try_from("macro|slides@macro.com".to_owned()).unwrap(),
        Entity {
            entity_id: DOCUMENT.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel { access_level },
    )
    .unwrap()
}

/// Versions of one document, newest last; version ids count from 1.
#[derive(Default)]
struct MemoryFiles {
    versions: Mutex<Vec<Vec<u8>>>,
    /// Files someone else saves right after the next reads, one per read
    /// (an open editor's autosave landing between an edit's read and write).
    saved_between: Mutex<Vec<Vec<u8>>>,
}

impl MemoryFiles {
    fn with(bytes: &[u8]) -> Arc<Self> {
        Arc::new(Self {
            versions: Mutex::new(vec![bytes.to_vec()]),
            ..Self::default()
        })
    }

    fn count(&self) -> usize {
        self.versions.lock().unwrap().len()
    }

    fn latest(&self) -> Vec<u8> {
        self.versions.lock().unwrap().last().unwrap().clone()
    }

    fn save_between(&self, bytes: Vec<u8>) {
        self.saved_between.lock().unwrap().push(bytes);
    }
}

#[async_trait::async_trait]
impl PresentationFiles for MemoryFiles {
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation> {
        assert_eq!(document_id, DOCUMENT);
        let mut versions = self.versions.lock().unwrap();
        let stored = StoredPresentation {
            bytes: versions.last().unwrap().clone(),
            version: versions.len() as i64,
        };
        let mut between = self.saved_between.lock().unwrap();
        if !between.is_empty() {
            versions.push(between.remove(0));
        }
        Ok(stored)
    }

    async fn write(
        &self,
        document_id: &str,
        bytes: Vec<u8>,
        expected: i64,
    ) -> anyhow::Result<PresentationWrite> {
        assert_eq!(document_id, DOCUMENT);
        let mut versions = self.versions.lock().unwrap();
        let latest = versions.len() as i64;
        if latest != expected {
            return Ok(PresentationWrite::Conflict { latest });
        }
        versions.push(bytes);
        Ok(PresentationWrite::Saved {
            version: latest + 1,
        })
    }
}

/// `bytes` with the text of `shape` on `slide` replaced, as an editor saves it.
fn with_text(bytes: &[u8], slide: u32, shape: u32, text: &str) -> Vec<u8> {
    let mut pres = Presentation::open(bytes.to_vec()).unwrap();
    pres.apply(
        &[EditOp::SetText {
            slide,
            shape,
            cell: None,
            text: text.into(),
        }],
        embedded_fonts(),
    )
    .unwrap();
    pres.save().unwrap()
}

/// The second slide's id and its first text shape's id.
fn second_slide_text_shape(bytes: &[u8]) -> (u32, u32) {
    let mut pres = Presentation::open(bytes.to_vec()).unwrap();
    let deck = pres.outline().unwrap();
    let slide = &deck.slides[1];
    let shape = slide
        .shapes
        .iter()
        .find(|s| s.text_editable && s.kind != ShapeKindName::Table)
        .expect("a text shape on the second slide");
    (slide.id, shape.id)
}

/// The first slide's id and its first text shape's id.
fn first_text_shape(bytes: &[u8]) -> (u32, u32) {
    let mut pres = Presentation::open(bytes.to_vec()).unwrap();
    let deck = pres.outline().unwrap();
    let slide = &deck.slides[0];
    let shape = slide
        .shapes
        .iter()
        .find(|s| s.text_editable && s.kind != ShapeKindName::Table)
        .expect("a text shape on the first slide");
    (slide.id, shape.id)
}

fn texts(bytes: &[u8]) -> Vec<String> {
    let mut pres = Presentation::open(bytes.to_vec()).unwrap();
    let deck = pres.outline().unwrap();
    deck.slides
        .iter()
        .flat_map(|s| s.shapes.iter())
        .flat_map(|s| s.paragraphs.iter().map(|p| p.text.clone()))
        .collect()
}

#[tokio::test]
async fn read_describes_shapes_tables_and_ids() {
    let service = PresentationService::new(MemoryFiles::with(DECK));
    let text = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap();
    assert!(text.starts_with("Presentation: "), "{text}");
    assert!(text.contains("\nSlide 1 (id "), "{text}");
    assert!(text.contains("(table"), "{text}");
    assert!(text.contains("row 0: | "), "{text}");
    assert!(text.contains("Theme colors: "), "{text}");
}

#[tokio::test]
async fn read_can_select_slides() {
    let service = PresentationService::new(MemoryFiles::with(DECK));
    let text = service
        .read(receipt(AccessLevel::View), Some(&[2]))
        .await
        .unwrap();
    assert!(text.contains("\nSlide 2 (id "), "{text}");
    assert!(!text.contains("\nSlide 1 (id "), "{text}");
}

#[tokio::test]
async fn edit_saves_one_new_version_and_describes_the_change() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let outcome = service
        .edit(
            receipt(AccessLevel::Edit),
            &[
                EditOp::SetText {
                    slide,
                    shape,
                    cell: None,
                    text: "Quarterly results, restated".into(),
                },
                EditOp::AddSlide {
                    layout: None,
                    after: Some(slide),
                    title: Some("Appendix".into()),
                    body: None,
                },
            ],
        )
        .await
        .unwrap();

    assert_eq!(files.count(), 2, "exactly one new version");
    assert_eq!(outcome.document_id, DOCUMENT);
    assert!(outcome.structure_changed);
    assert_eq!(outcome.created.len(), 1);
    assert!(outcome.created[0].shape.is_none());
    assert!(
        outcome
            .changed_slides
            .contains("Quarterly results, restated"),
        "{}",
        outcome.changed_slides
    );
    let saved = texts(&files.latest());
    assert!(saved.iter().any(|t| t == "Quarterly results, restated"));
    assert!(saved.iter().any(|t| t == "Appendix"));
}

#[tokio::test]
async fn shape_links_are_set_and_described() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let outcome = service
        .edit(
            receipt(AccessLevel::Edit),
            &[EditOp::SetShapeLink {
                slide,
                shapes: vec![shape],
                link: "#lastslide".into(),
                tip: Some("Skip to the end".into()),
            }],
        )
        .await
        .unwrap();
    assert!(
        outcome
            .changed_slides
            .contains("link: #lastslide (ScreenTip \"Skip to the end\")"),
        "{}",
        outcome.changed_slides
    );
}

#[tokio::test]
async fn text_direction_and_guides_are_set_and_described() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let ops: Vec<EditOp> = serde_json::from_value(serde_json::json!([
        { "op": "formatBody", "slide": slide, "shape": shape,
          "props": { "direction": "vert270" } },
        { "op": "setGuides", "guides": [
            { "orient": "vertical", "position": 480 },
            { "orient": "horizontal", "position": 270 }
        ] }
    ]))
    .unwrap();
    let outcome = service
        .edit(receipt(AccessLevel::Edit), &ops)
        .await
        .unwrap();
    assert!(
        outcome.changed_slides.contains(" text direction=vert270"),
        "{}",
        outcome.changed_slides
    );
    let text = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap();
    assert!(
        text.contains("Drawing guides: vertical at x=480, horizontal at y=270"),
        "{text}"
    );
}

#[tokio::test]
async fn masters_smart_art_equations_and_comments_are_described() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, _) = first_text_shape(DECK);
    let ops: Vec<EditOp> = serde_json::from_value(serde_json::json!([
        { "op": "insertEquation", "slide": slide, "latex": "a^2+b^2=c^2" },
        { "op": "addShape", "slide": slide,
          "shape": { "kind": "smartArt", "layout": "process1",
                     "items": [{ "text": "Plan" }, { "text": "Ship" }] },
          "x": 100, "y": 100, "w": 400, "h": 200 },
        { "op": "addComment", "slide": slide, "text": "Check this", "author": "Ann Lee" }
    ]))
    .unwrap();
    service
        .edit(receipt(AccessLevel::Edit), &ops)
        .await
        .unwrap();
    let text = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap();
    for expected in [
        "Slide masters (",
        "- master 2147483648 ",
        "equations: @0 \"a^2+b^2=c^2\" display",
        "SmartArt layout \"Basic Process\" (process1; nodes editable)",
        "- node ",
        ": \"Plan\"",
        "comments:",
        "by \"Ann Lee\"",
        ": \"Check this\"",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in:\n{text}");
    }
}

#[tokio::test]
async fn animations_are_edited_and_described() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let fly_in = serde_json::from_value(serde_json::json!({
        "shapeId": shape, "class": "entrance", "effect": "flyIn",
        "direction": "left", "delayMs": 250
    }))
    .unwrap();
    let outcome = service
        .edit(
            receipt(AccessLevel::Edit),
            &[EditOp::SetAnimations {
                slide,
                animations: vec![fly_in],
            }],
        )
        .await
        .unwrap();
    let line = "animation 0: entrance flyIn left, on click, delay 250 ms, 500 ms";
    assert!(
        outcome.changed_slides.contains(line),
        "{}",
        outcome.changed_slides
    );
    let text = service
        .read(receipt(AccessLevel::View), Some(&[1]))
        .await
        .unwrap();
    assert!(text.contains(line), "{text}");
}

#[tokio::test]
async fn rejected_batches_save_nothing() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let error = service
        .edit(
            receipt(AccessLevel::Edit),
            &[
                EditOp::SetText {
                    slide,
                    shape,
                    cell: None,
                    text: "Applied first".into(),
                },
                EditOp::DeleteShape {
                    slide,
                    shape: 99_999,
                },
            ],
        )
        .await
        .unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<PresentationError>(),
            Some(PresentationError::Rejected(_))
        ),
        "{error:#}"
    );
    assert!(error.to_string().contains("no changes were saved"));
    assert_eq!(files.count(), 1);
}

#[tokio::test]
async fn batch_size_is_bounded() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let error = service
        .edit(receipt(AccessLevel::Edit), &[])
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<PresentationError>(),
        Some(PresentationError::BatchSize)
    ));
    let (slide, _) = first_text_shape(DECK);
    let too_many = vec![
        EditOp::SetSlideHidden {
            slide,
            hidden: false
        };
        MAX_OPERATIONS + 1
    ];
    assert!(
        service
            .edit(receipt(AccessLevel::Edit), &too_many)
            .await
            .is_err()
    );
    assert_eq!(files.count(), 1);
}

#[tokio::test]
async fn unreadable_files_are_reported() {
    let service = PresentationService::new(MemoryFiles::with(b"not a zip"));
    let error = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<PresentationError>(),
            Some(PresentationError::Unreadable(_))
        ),
        "{error:#}"
    );
}

#[tokio::test]
async fn hosts_without_storage_fail_clearly() {
    let service = PresentationService::new(Arc::new(NoPresentationFiles));
    let error = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("cannot be opened from this host"));
}

#[tokio::test]
async fn edited_copy_leaves_the_original_alone() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let (copy, outcome) = service
        .edited_copy(
            receipt(AccessLevel::View),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Bonjour".into(),
            }],
        )
        .await
        .unwrap();
    assert!(texts(&copy).contains(&"Bonjour".to_owned()));
    assert!(
        outcome.changed_slides.contains("Bonjour"),
        "{}",
        outcome.changed_slides
    );
    // Nothing was written over the original.
    assert_eq!(files.count(), 1);
    assert!(!texts(&files.latest()).contains(&"Bonjour".to_owned()));
    // A copy without operations keeps the original bytes exactly.
    let (plain, _) = service
        .edited_copy(receipt(AccessLevel::View), &[])
        .await
        .unwrap();
    assert_eq!(plain, DECK);
}

#[tokio::test]
async fn read_reports_sections_and_header_footer() {
    let service = PresentationService::new(MemoryFiles::with(SECTIONED));
    let text = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap();
    assert!(
        text.contains(
            "Section \"Introduction\" (id {C76F8F79-DBED-5BDD-9DD0-E9E75A5DAD59}): slides 1-2\n"
        ),
        "{text}"
    );
    assert!(text.contains("Section \"Appendix\" (id "), "{text}");
    assert!(text.contains("  header & footer: slide number"), "{text}");
}

#[tokio::test]
async fn section_edits_report_the_new_section() {
    let files = MemoryFiles::with(SECTIONED);
    let service = PresentationService::new(files.clone());
    let slides: Vec<u32> = Presentation::open(SECTIONED.to_vec())
        .unwrap()
        .slides()
        .iter()
        .map(|s| s.id)
        .collect();
    let outcome = service
        .edit(
            receipt(AccessLevel::Edit),
            &[
                EditOp::AddSection {
                    name: "Wrap-up".into(),
                    before_slide: slides[4],
                },
                EditOp::SetHeaderFooter {
                    slides: None,
                    slide_number: Some(true),
                    date: None,
                    date_text: None,
                    date_format: None,
                    footer: Some(true),
                    footer_text: Some("Draft".into()),
                    not_on_title: false,
                },
            ],
        )
        .await
        .unwrap();
    assert!(outcome.structure_changed);
    let section = outcome.created[0].section.clone().unwrap();
    assert!(
        outcome
            .changed_slides
            .contains(&format!("Section \"Wrap-up\" (id {section}): slide 5")),
        "{}",
        outcome.changed_slides
    );
    assert!(
        outcome.changed_slides.contains("footer \"Draft\""),
        "{}",
        outcome.changed_slides
    );
}

#[test]
fn descriptions_mention_crops_adjustments_and_effects_only_when_present() {
    let pictures = include_bytes!(
        "../../../../../engines/pptx_engine/tests/corpus/generated/pictures-crop-effects.pptx"
    );
    let text = describe(&mut Presentation::open(pictures.to_vec()).unwrap(), None).unwrap();
    assert!(text.contains("  picture: crop left 25%\n"), "{text}");
    assert!(
        text.contains("picture: crop left -20%, right -20%"),
        "{text}"
    );
    assert!(text.contains("picture: recolor grayscale\n"), "{text}");
    assert!(text.contains("picture: transparency 50%\n"), "{text}");
    assert!(
        text.contains("picture: brightness +30%; contrast +40%\n"),
        "{text}"
    );
    let effects = include_bytes!(
        "../../../../../engines/pptx_engine/tests/corpus/generated/effects-shadow-glow-reflection.pptx"
    );
    let text = describe(&mut Presentation::open(effects.to_vec()).unwrap(), None).unwrap();
    assert!(text.contains("effects: glow 4 pt #FFC000\n"), "{text}");
    assert!(text.contains("effects: soft edges 2.5 pt\n"), "{text}");
    assert!(
        text.contains("effects: shadow outerBottomRight\n")
            && text.contains("effects: outer shadow #000000 blur 12 pt, 8 pt at 90°\n")
            && text.contains("blur 3 pt, 2 pt at 90° (from the theme)\n"),
        "{text}"
    );
    let plain = describe(&mut Presentation::open(DECK.to_vec()).unwrap(), None).unwrap();
    assert!(
        !plain.contains("picture:") && !plain.contains("effects:"),
        "{plain}"
    );
}

#[tokio::test]
async fn an_edit_never_overwrites_a_version_saved_after_its_read() {
    let files = MemoryFiles::with(DECK);
    let (their_slide, their_shape) = second_slide_text_shape(DECK);
    // An open editor saves its own change while the edit is being applied.
    files.save_between(with_text(DECK, their_slide, their_shape, "Editor's change"));
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    service
        .edit(
            receipt(AccessLevel::Edit),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Agent's change".into(),
            }],
        )
        .await
        .unwrap();

    assert_eq!(files.count(), 3, "the editor's version, then the edit's");
    let latest = texts(&files.latest());
    assert!(latest.contains(&"Editor's change".to_owned()), "{latest:?}");
    assert!(latest.contains(&"Agent's change".to_owned()), "{latest:?}");
}

#[tokio::test]
async fn an_edit_gives_up_when_the_deck_keeps_changing() {
    let files = MemoryFiles::with(DECK);
    let (their_slide, their_shape) = second_slide_text_shape(DECK);
    for n in 0..MAX_EDIT_ATTEMPTS {
        files.save_between(with_text(
            DECK,
            their_slide,
            their_shape,
            &format!("Save {n}"),
        ));
    }
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let error = service
        .edit(
            receipt(AccessLevel::Edit),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Agent's change".into(),
            }],
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            error.downcast_ref::<PresentationError>(),
            Some(PresentationError::Busy)
        ),
        "{error:#}"
    );
    assert_eq!(files.count(), 1 + MAX_EDIT_ATTEMPTS as usize);
    assert!(!texts(&files.latest()).contains(&"Agent's change".to_owned()));
}

#[tokio::test]
async fn save_stores_only_on_top_of_the_latest_version() {
    let files = MemoryFiles::with(DECK);
    let service = PresentationService::new(files.clone());
    let (slide, shape) = first_text_shape(DECK);
    let first = with_text(DECK, slide, shape, "First save");

    let saved = service
        .save(receipt(AccessLevel::Edit), first, 1)
        .await
        .unwrap();
    assert_eq!(saved, PresentationWrite::Saved { version: 2 });

    // A save based on version 1 would drop version 2.
    let stale = with_text(DECK, slide, shape, "Stale save");
    let refused = service
        .save(receipt(AccessLevel::Edit), stale, 1)
        .await
        .unwrap();
    assert_eq!(refused, PresentationWrite::Conflict { latest: 2 });
    assert_eq!(files.count(), 2);
    assert!(texts(&files.latest()).contains(&"First save".to_owned()));
}
