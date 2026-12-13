use super::*;
use crate::rendered_images::{RenderedImageStore, fake::FakeRenderedImages};
use entity_access_core::models::{Entity, EntityPermission, EntityType, RequiredPermission};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel;
use pptx_engine::inspect::ShapeKindName;
use std::sync::Mutex;

const DOCUMENT: &str = "019fd3b9-3c6c-7c05-89c2-a27f01218140";
const DECK: &[u8] = include_bytes!(
    "../../../../../engines/pptx/pptx_engine/tests/corpus/generated/tables-financial-statement.pptx"
);
/// A deck with sections and slide-number and date fields.
const SECTIONED: &[u8] = include_bytes!(
    "../../../../../engines/pptx/pptx_engine/tests/corpus/generated/slide-features.pptx"
);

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

/// The uploaded file of a deck without a live room: read, never written.
struct MemoryFiles(Vec<u8>);

impl MemoryFiles {
    fn with(bytes: &[u8]) -> Arc<Self> {
        Arc::new(Self(bytes.to_vec()))
    }
}

#[async_trait::async_trait]
impl PresentationFiles for MemoryFiles {
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation> {
        assert_eq!(document_id, DOCUMENT);
        Ok(StoredPresentation {
            bytes: self.0.clone(),
            version: 1,
        })
    }
}

/// A live room, created from the uploaded file on the first edit as
/// office_runtime upgrades it.
#[derive(Default)]
struct FakeLive {
    upload: Vec<u8>,
    room: Mutex<Option<Vec<u8>>>,
    writes: Mutex<usize>,
    /// Others keep changing the room: every edit gives up.
    busy: bool,
}

impl FakeLive {
    fn room(&self) -> Option<Vec<u8>> {
        self.room.lock().unwrap().clone()
    }

    fn writes(&self) -> usize {
        *self.writes.lock().unwrap()
    }
}

impl LivePresentationStore for FakeLive {
    fn export_pptx<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> crate::ports::BoxedPresentationFuture<'a, Option<Vec<u8>>> {
        assert_eq!(access.entity().entity_id, DOCUMENT);
        Box::pin(async move { Ok(self.room()) })
    }

    fn edit<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<EditAccessLevel>,
        ops: Vec<EditOp>,
    ) -> crate::ports::BoxedPresentationFuture<'a, crate::ports::LivePresentationEdit> {
        assert_eq!(access.entity().entity_id, DOCUMENT);
        Box::pin(async move {
            if self.busy {
                return Err(LivePresentationError::Busy.into());
            }
            let mut room = self.room.lock().unwrap();
            let bytes = room.clone().unwrap_or_else(|| self.upload.clone());
            let mut presentation = Presentation::open(bytes)?;
            let result = presentation
                .apply(&ops, embedded_fonts())
                .map_err(|e| LivePresentationError::Rejected(e.to_string()))?;
            *room = Some(presentation.save()?);
            *self.writes.lock().unwrap() += 1;
            Ok(crate::ports::LivePresentationEdit {
                presentation,
                result,
            })
        })
    }
}

/// A service over `bytes` uploaded and no live room yet, and that room.
fn deck(bytes: &[u8]) -> (PresentationService, Arc<FakeLive>) {
    let live = Arc::new(FakeLive {
        upload: bytes.to_vec(),
        ..FakeLive::default()
    });
    (
        PresentationService::new(MemoryFiles::with(bytes), live.clone()),
        live,
    )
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
    let service = deck(DECK).0;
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
    let service = deck(DECK).0;
    let text = service
        .read(receipt(AccessLevel::View), Some(&[2]))
        .await
        .unwrap();
    assert!(text.contains("\nSlide 2 (id "), "{text}");
    assert!(!text.contains("\nSlide 1 (id "), "{text}");
}

#[tokio::test]
async fn edit_writes_the_live_room_once_and_describes_the_change() {
    let (service, live) = deck(DECK);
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

    assert_eq!(live.writes(), 1, "exactly one write");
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
    let saved = texts(&live.room().unwrap());
    assert!(saved.iter().any(|t| t == "Quarterly results, restated"));
    assert!(saved.iter().any(|t| t == "Appendix"));
}

#[tokio::test]
async fn shape_links_are_set_and_described() {
    let service = deck(DECK).0;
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
    let service = deck(DECK).0;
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
    let service = deck(DECK).0;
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
    let service = deck(DECK).0;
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
    let (service, live) = deck(DECK);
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
    assert_eq!(live.writes(), 0);
}

#[tokio::test]
async fn batch_size_is_bounded() {
    let (service, live) = deck(DECK);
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
    assert_eq!(live.writes(), 0);
}

#[tokio::test]
async fn unreadable_files_are_reported() {
    let service = deck(b"not a zip").0;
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
    let service = PresentationService::new(
        Arc::new(NoPresentationFiles),
        Arc::new(crate::ports::NoLivePresentations),
    );
    let error = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("cannot be opened from this host"));
    let (slide, _) = first_text_shape(DECK);
    let error = service
        .edit(
            receipt(AccessLevel::Edit),
            &[EditOp::SetSlideHidden {
                slide,
                hidden: true,
            }],
        )
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("cannot be edited from this host"));
}

#[tokio::test]
async fn edited_copy_leaves_the_original_alone() {
    let (service, live) = deck(DECK);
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
    assert_eq!(live.writes(), 0);
    assert!(live.room().is_none());
    // A copy without operations keeps the original bytes exactly.
    let (plain, _) = service
        .edited_copy(receipt(AccessLevel::View), &[])
        .await
        .unwrap();
    assert_eq!(plain, DECK);
}

#[tokio::test]
async fn read_reports_sections_and_header_footer() {
    let service = deck(SECTIONED).0;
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
    let (service, _live) = deck(SECTIONED);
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
        "../../../../../engines/pptx/pptx_engine/tests/corpus/generated/pictures-crop-effects.pptx"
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
        "../../../../../engines/pptx/pptx_engine/tests/corpus/generated/effects-shadow-glow-reflection.pptx"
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
async fn reads_renders_and_copies_come_from_the_live_room_when_there_is_one() {
    let (service, live) = deck(DECK);
    let (slide, shape) = first_text_shape(DECK);
    *live.room.lock().unwrap() = Some(with_text(DECK, slide, shape, "Live change"));

    let text = service
        .read(receipt(AccessLevel::View), None)
        .await
        .unwrap();
    assert!(text.contains("Live change"), "{text}");
    let (copy, _) = service
        .edited_copy(receipt(AccessLevel::View), &[])
        .await
        .unwrap();
    assert!(texts(&copy).contains(&"Live change".to_owned()));
}

#[tokio::test]
async fn an_edit_applies_on_top_of_the_live_room() {
    let (service, live) = deck(DECK);
    let (their_slide, their_shape) = second_slide_text_shape(DECK);
    // Someone already changed the live deck in the editor.
    *live.room.lock().unwrap() = Some(with_text(DECK, their_slide, their_shape, "Editor's change"));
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

    let latest = texts(&live.room().unwrap());
    assert!(latest.contains(&"Editor's change".to_owned()), "{latest:?}");
    assert!(latest.contains(&"Agent's change".to_owned()), "{latest:?}");
}

#[tokio::test]
async fn an_edit_reports_a_room_that_keeps_changing() {
    let live = Arc::new(FakeLive {
        upload: DECK.to_vec(),
        busy: true,
        ..FakeLive::default()
    });
    let service = PresentationService::new(MemoryFiles::with(DECK), live.clone());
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
    assert_eq!(live.writes(), 0);
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn slide_count(bytes: &[u8]) -> usize {
    Presentation::open(bytes.to_vec()).unwrap().slides().len()
}

fn png_size(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(PNG_SIGNATURE));
    let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (word(16), word(20))
}

#[tokio::test]
async fn render_stores_one_image_per_slide_for_two_slides() {
    let images = Arc::new(FakeRenderedImages::default());
    let service = deck(SECTIONED).0.with_images(images.clone());

    let rendered = service
        .render(receipt(AccessLevel::View), &owner(), Some(&[2, 1]))
        .await
        .unwrap();

    assert_eq!(rendered.slide_count as usize, slide_count(SECTIONED));
    assert!(rendered.omitted.is_empty());
    let slides: Vec<_> = rendered
        .images
        .iter()
        .map(|image| image.slides.clone())
        .collect();
    assert_eq!(slides, vec![vec![2], vec![1]]);
    for image in &rendered.images {
        assert_eq!(png_size(&image.png), (image.width, image.height));
        assert_eq!(image.width, 1568);
    }
    let saved = images.saved();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved[0].owner, "macro|slides@macro.com");
    assert_eq!(
        saved[0].name,
        format!("presentation-{DOCUMENT}-slides-2.png")
    );
    assert_eq!(saved[0].png, rendered.images[0].png);
    assert_eq!(rendered.images[0].file_id, "file-0");
}

#[tokio::test]
async fn render_puts_more_slides_on_one_sheet_and_is_deterministic() {
    let count = slide_count(SECTIONED);
    assert!(count >= 3, "the deck has {count} slides");
    let service = deck(SECTIONED)
        .0
        .with_images(Arc::new(FakeRenderedImages::default()));

    let first = service
        .render(receipt(AccessLevel::View), &owner(), Some(&[1, 2, 3]))
        .await
        .unwrap();
    let again = service
        .render(receipt(AccessLevel::View), &owner(), Some(&[1, 2, 3]))
        .await
        .unwrap();

    assert_eq!(first.images.len(), 1);
    assert_eq!(first.images[0].slides, vec![1, 2, 3]);
    assert_eq!(png_size(&first.images[0].png).0, 1568);
    assert_eq!(first.images[0].png, again.images[0].png);
}

#[tokio::test]
async fn render_refuses_a_slide_outside_the_deck() {
    let service = deck(DECK)
        .0
        .with_images(Arc::new(FakeRenderedImages::default()));

    let error = service
        .render(receipt(AccessLevel::View), &owner(), Some(&[999]))
        .await
        .unwrap_err();

    assert!(matches!(
        error.downcast_ref::<PresentationError>(),
        Some(PresentationError::NoSuchSlide { slide: 999, .. })
    ));
}

#[tokio::test]
async fn rendered_images_are_read_back_only_for_their_presentation() {
    let images = Arc::new(FakeRenderedImages::default());
    let service = deck(DECK).0.with_images(images.clone());
    let rendered = service
        .render(receipt(AccessLevel::View), &owner(), Some(&[1]))
        .await
        .unwrap();

    let png = service
        .rendered_image(receipt(AccessLevel::View), &rendered.images[0].file_id)
        .await
        .unwrap();

    assert_eq!(png.as_deref(), Some(rendered.images[0].png.as_slice()));
    assert_eq!(
        images
            .read_png(
                &rendered.images[0].file_id,
                "presentation-another-document-"
            )
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn an_edit_preview_renders_only_the_changed_slides() {
    let images = Arc::new(FakeRenderedImages::default());
    let service = deck(DECK).0.with_images(images.clone());
    let (slide, shape) = first_text_shape(DECK);
    let number = Presentation::open(DECK.to_vec())
        .unwrap()
        .slides()
        .iter()
        .position(|s| s.id == slide)
        .unwrap() as u32
        + 1;

    let edit = service
        .edit_with_preview(
            receipt(AccessLevel::Edit),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Restated".into(),
            }],
            EditPreview::ChangedSlides { owner: owner() },
        )
        .await
        .unwrap();

    let preview = edit.preview.expect("a changed slide is shown");
    assert_eq!(preview.images.len(), 1);
    assert_eq!(preview.images[0].slides, vec![number]);
    assert_eq!(images.saved().len(), 1);
}

#[tokio::test]
async fn an_edit_without_preview_renders_nothing() {
    let images = Arc::new(FakeRenderedImages::default());
    let service = deck(DECK).0.with_images(images.clone());
    let (slide, shape) = first_text_shape(DECK);

    let edit = service
        .edit_with_preview(
            receipt(AccessLevel::Edit),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Restated".into(),
            }],
            EditPreview::None,
        )
        .await
        .unwrap();

    assert!(edit.preview.is_none());
    assert!(images.saved().is_empty());
}

#[tokio::test]
async fn deleting_a_slide_previews_nothing() {
    let images = Arc::new(FakeRenderedImages::default());
    let service = deck(SECTIONED).0.with_images(images.clone());
    let last = Presentation::open(SECTIONED.to_vec())
        .unwrap()
        .slides()
        .last()
        .unwrap()
        .id;

    let edit = service
        .edit_with_preview(
            receipt(AccessLevel::Edit),
            &[EditOp::DeleteSlide { slide: last }],
            EditPreview::ChangedSlides { owner: owner() },
        )
        .await
        .unwrap();

    assert!(edit.outcome.structure_changed);
    assert!(edit.preview.is_none());
    assert!(images.saved().is_empty());
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|slides@macro.com".to_owned()).unwrap()
}

/// An image store that is down.
struct DownImages;

#[async_trait::async_trait]
impl RenderedImageStore for DownImages {
    async fn save_png(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _name: &str,
        _png: Vec<u8>,
    ) -> anyhow::Result<crate::rendered_images::StoredImage> {
        anyhow::bail!("static file service unavailable")
    }

    async fn read_png(
        &self,
        _file_id: &str,
        _name_prefix: &str,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        anyhow::bail!("static file service unavailable")
    }
}

#[tokio::test]
async fn an_edit_is_saved_without_a_preview_when_images_cannot_be_stored() {
    let (service, live) = deck(DECK);
    let service = service.with_images(Arc::new(DownImages));
    let (slide, shape) = first_text_shape(DECK);

    let edit = service
        .edit_with_preview(
            receipt(AccessLevel::Edit),
            &[EditOp::SetText {
                slide,
                shape,
                cell: None,
                text: "Saved anyway".into(),
            }],
            EditPreview::ChangedSlides { owner: owner() },
        )
        .await
        .unwrap();

    assert!(edit.preview.is_none());
    assert_eq!(live.writes(), 1, "the edit is saved");
    assert!(
        texts(&live.room().unwrap())
            .iter()
            .any(|t| t == "Saved anyway")
    );
}

#[tokio::test]
async fn a_render_id_that_is_not_a_file_id_is_not_looked_up() {
    let service = deck(DECK).0.with_images(Arc::new(DownImages));

    for id in ["", "../other", "a/b", "file%2F1"] {
        let png = service
            .rendered_image(receipt(AccessLevel::View), id)
            .await
            .unwrap();
        assert_eq!(png, None, "{id}");
    }
}
