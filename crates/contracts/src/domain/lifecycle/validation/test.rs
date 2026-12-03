use uuid::Uuid;

use crate::domain::lifecycle::fixtures::{
    AVERY, MSA, ORDER_FORM, SARAH, SARAH_SIGNATURE, SARAH_SIGNS_AT, SARAH_TITLE, acme_fields,
    acme_input, at, field, sent_of, sign_as, signing, text, typed,
};
use crate::domain::lifecycle::{
    create_draft, decline_packet, replace_document, set_fields, void_packet,
};
use crate::domain::models::{
    AdoptedSignature, DatabaseId, DocumentId, DocumentSource, DraftInput, DraftRecipient, FieldBox,
    FieldId, FieldKind, MAX_MARK_LENGTH, Packet, PacketDocument, PacketError, PacketField,
    RecipientId, RecipientRole,
};

fn refusal(input: DraftInput) -> PacketError {
    create_draft(input, at("2026-11-09T21:02:11Z")).unwrap_err()
}

fn draft() -> Packet {
    create_draft(acme_input(), at("2026-11-09T21:02:11Z")).unwrap()
}

fn signature_in(area: FieldBox) -> PacketField {
    PacketField {
        id: SARAH_SIGNATURE,
        document_id: MSA,
        page: 13,
        recipient_id: SARAH,
        kind: FieldKind::Signature,
        required: true,
        area,
        value: None,
    }
}

#[test]
fn a_draft_needs_a_title_of_at_most_200_characters() {
    let mut blank = acme_input();
    blank.title = "   ".to_owned();
    let mut long = acme_input();
    long.title = "t".repeat(201);
    let mut longest = acme_input();
    longest.title = format!("  {}  ", "é".repeat(200));

    assert_eq!(refusal(blank), PacketError::Invalid("the title is empty"));
    assert_eq!(refusal(long), PacketError::Invalid("the title is too long"));
    let packet = create_draft(longest, at("2026-11-09T21:02:11Z")).unwrap();
    assert_eq!(packet.title, "é".repeat(200));
}

#[test]
fn a_draft_holds_1_to_20_documents() {
    let mut none = acme_input();
    none.documents = Vec::new();
    let mut many = acme_input();
    many.documents = (0..21)
        .map(|index| PacketDocument {
            id: DocumentId(Uuid::from_u128(0xD100 + index)),
            name: "Exhibit".to_owned(),
            page_count: 1,
            source: DocumentSource::Upload,
            converted_from: None,
            sha256: format!("{index:064x}"),
        })
        .collect();

    assert_eq!(
        refusal(none),
        PacketError::Invalid("the packet has no documents")
    );
    assert_eq!(
        refusal(many),
        PacketError::Invalid("the packet has too many documents")
    );
}

#[test]
fn a_draft_goes_to_at_most_50_recipients() {
    let mut input = acme_input();
    input.recipients = (0..51)
        .map(|index| DraftRecipient {
            id: RecipientId(Uuid::from_u128(0xA100 + index)),
            name: format!("Signer {index}"),
            email: format!("signer{index}@acme.example"),
            role: RecipientRole::Signer,
            is_sender: false,
        })
        .collect();

    assert_eq!(
        refusal(input),
        PacketError::Invalid("the packet has too many recipients")
    );
}

#[test]
fn a_draft_may_go_to_nobody_yet() {
    let mut input = acme_input();
    input.recipients = Vec::new();

    let packet = create_draft(input, at("2026-11-09T21:02:11Z")).unwrap();

    assert!(packet.recipients.is_empty());
}

#[test]
fn a_recipient_needs_a_name_of_at_most_200_characters() {
    let mut blank = acme_input();
    blank.recipients[0].name = " ".to_owned();
    let mut long = acme_input();
    long.recipients[0].name = "n".repeat(201);
    let mut padded = acme_input();
    padded.recipients[0].name = " Sarah Chen ".to_owned();

    assert_eq!(
        refusal(blank),
        PacketError::Invalid("a recipient's name is empty")
    );
    assert_eq!(
        refusal(long),
        PacketError::Invalid("a recipient's name is too long")
    );
    let packet = create_draft(padded, at("2026-11-09T21:02:11Z")).unwrap();
    assert_eq!(packet.recipient(SARAH).unwrap().name, "Sarah Chen");
}

#[test]
fn a_recipient_needs_a_valid_email_of_at_most_320_characters() {
    let mut long = acme_input();
    long.recipients[0].email = format!("{}@acme.example", "s".repeat(308));
    let mut missing_domain = acme_input();
    missing_domain.recipients[0].email = "sarah.chen".to_owned();
    let mut padded = acme_input();
    padded.recipients[0].email = " sarah.chen@acme.example".to_owned();

    assert_eq!(
        refusal(long),
        PacketError::Invalid("a recipient's email is too long")
    );
    assert_eq!(
        refusal(missing_domain),
        PacketError::Invalid("a recipient's email is not valid")
    );
    assert_eq!(
        refusal(padded),
        PacketError::Invalid("a recipient's email is not valid")
    );
}

#[test]
fn recipients_of_a_draft_have_ids_of_their_own() {
    let mut input = acme_input();
    input.recipients[1].id = SARAH;

    assert_eq!(
        refusal(input),
        PacketError::Invalid("two recipients share an id")
    );
}

#[test]
fn a_company_has_at_most_200_characters() {
    let mut long = acme_input();
    long.company = Some("c".repeat(201));
    let mut named = acme_input();
    named.company = Some("Acme".to_owned());

    assert_eq!(
        refusal(long),
        PacketError::Invalid("the company is too long")
    );
    let packet = create_draft(named, at("2026-11-09T21:02:11Z")).unwrap();
    assert_eq!(packet.company.as_deref(), Some("Acme"));
}

#[test]
fn a_signing_window_is_1_to_365_days() {
    for days in [0, 366] {
        let mut input = acme_input();
        input.expiration_days = days;

        assert_eq!(
            refusal(input),
            PacketError::Invalid("the signing window is too short or too long")
        );
    }

    let mut longest = acme_input();
    longest.expiration_days = 365;
    assert!(create_draft(longest, at("2026-11-09T21:02:11Z")).is_ok());
}

#[test]
fn reminders_are_1_to_90_days_apart_or_off() {
    for days in [0, 91] {
        let mut input = acme_input();
        input.reminder_days = Some(days);

        assert_eq!(
            refusal(input),
            PacketError::Invalid("reminders are too close together or too far apart")
        );
    }

    let mut off = acme_input();
    off.reminder_days = None;
    assert!(create_draft(off, at("2026-11-09T21:02:11Z")).is_ok());
}

#[test]
fn a_draft_lives_in_at_most_20_databases() {
    let mut input = acme_input();
    input.database_ids = (0..21)
        .map(|index| DatabaseId(Uuid::from_u128(0xDB100 + index)))
        .collect();

    assert_eq!(
        refusal(input),
        PacketError::Invalid("the packet is in too many databases")
    );
}

#[test]
fn a_packet_holds_at_most_2000_fields() {
    let fields = (0..2001)
        .map(|index| {
            field(
                FieldId(Uuid::from_u128(0xF100 + index)),
                MSA,
                13,
                SARAH,
                FieldKind::Text,
                0.1,
                0.7,
            )
        })
        .collect();

    assert_eq!(
        set_fields(&draft(), fields),
        Err(PacketError::Invalid("the packet has too many fields"))
    );
}

#[test]
fn fields_have_ids_of_their_own() {
    let fields = vec![
        field(
            SARAH_SIGNATURE,
            MSA,
            13,
            SARAH,
            FieldKind::Signature,
            0.1,
            0.7,
        ),
        field(
            SARAH_SIGNATURE,
            MSA,
            13,
            AVERY,
            FieldKind::Signature,
            0.55,
            0.7,
        ),
    ];

    assert_eq!(
        set_fields(&draft(), fields),
        Err(PacketError::Invalid("two fields share an id"))
    );
}

#[test]
fn a_field_has_a_real_size_and_lies_on_its_page() {
    let off_the_page = [
        // Not a number at all.
        FieldBox {
            x_pct: f64::NAN,
            y_pct: 0.7,
            width_pct: 0.3,
            height_pct: 0.05,
        },
        FieldBox {
            x_pct: 0.1,
            y_pct: 0.7,
            width_pct: f64::INFINITY,
            height_pct: 0.05,
        },
        // Starts left of or above the page.
        FieldBox {
            x_pct: -0.01,
            y_pct: 0.7,
            width_pct: 0.3,
            height_pct: 0.05,
        },
        FieldBox {
            x_pct: 0.1,
            y_pct: -0.01,
            width_pct: 0.3,
            height_pct: 0.05,
        },
        // Has no width or no height.
        FieldBox {
            x_pct: 0.1,
            y_pct: 0.7,
            width_pct: 0.0,
            height_pct: 0.05,
        },
        FieldBox {
            x_pct: 0.1,
            y_pct: 0.7,
            width_pct: 0.3,
            height_pct: -0.05,
        },
        // Runs past the right or bottom edge.
        FieldBox {
            x_pct: 0.8,
            y_pct: 0.7,
            width_pct: 0.3,
            height_pct: 0.05,
        },
        FieldBox {
            x_pct: 0.1,
            y_pct: 0.97,
            width_pct: 0.3,
            height_pct: 0.05,
        },
    ];

    for area in off_the_page {
        assert_eq!(
            set_fields(&draft(), vec![signature_in(area)]),
            Err(PacketError::Invalid("a field's box is not on its page")),
            "{area:?}"
        );
    }
}

#[test]
fn a_field_may_touch_the_page_edge_within_rounding() {
    let to_the_corner = FieldBox {
        x_pct: 0.7,
        y_pct: 0.95,
        width_pct: 0.300_000_5,
        height_pct: 0.050_000_5,
    };

    let placed = set_fields(&draft(), vec![signature_in(to_the_corner)]).unwrap();

    assert_eq!(placed.fields[0].area, to_the_corner);
}

#[test]
fn a_field_that_arrives_filled_is_stored_empty() {
    let mut fields = acme_fields();
    fields[1].value = Some(text("VP, Operations"));

    let placed = set_fields(&draft(), fields).unwrap();

    assert_eq!(placed.fields.len(), 6);
    assert!(placed.fields.iter().all(|field| field.value.is_none()));
}

#[test]
fn text_entered_in_a_field_has_at_most_2000_characters() {
    let packet = sent_of(acme_input());

    let too_long = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text(&"v".repeat(2001)))]),
        at(SARAH_SIGNS_AT),
    );
    let longest = sign_as(
        &packet,
        SARAH,
        &signing([(SARAH_TITLE, text(&"v".repeat(2000)))]),
        at(SARAH_SIGNS_AT),
    );

    assert_eq!(
        too_long,
        Err(PacketError::Invalid("a field's text is too long"))
    );
    assert!(longest.is_ok());
}

#[test]
fn a_typed_signature_or_initials_has_at_most_200_characters() {
    let packet = sent_of(acme_input());
    let mut long_signature = signing([(SARAH_TITLE, text("VP, Operations"))]);
    long_signature.signature = typed(&"s".repeat(201));
    let mut long_initials = signing([(SARAH_TITLE, text("VP, Operations"))]);
    long_initials.initials = typed(&"s".repeat(201));

    for input in [long_signature, long_initials] {
        assert_eq!(
            sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT)),
            Err(PacketError::Invalid("a typed signature is too long"))
        );
    }
}

#[test]
fn a_drawn_or_uploaded_mark_is_an_image_of_limited_size() {
    let packet = sent_of(acme_input());
    let mut not_an_image = signing([(SARAH_TITLE, text("VP, Operations"))]);
    not_an_image.signature = AdoptedSignature::Drawn {
        data_url: "data:text/html;base64,PHNjcmlwdD4=".to_owned(),
    };
    let mut too_large = signing([(SARAH_TITLE, text("VP, Operations"))]);
    too_large.initials = AdoptedSignature::Image {
        data_url: format!("data:image/png;base64,{}", "A".repeat(MAX_MARK_LENGTH)),
    };

    assert_eq!(
        sign_as(&packet, SARAH, &not_an_image, at(SARAH_SIGNS_AT)),
        Err(PacketError::Invalid(
            "a signature image is not a PNG or JPEG"
        ))
    );
    assert_eq!(
        sign_as(&packet, SARAH, &too_large, at(SARAH_SIGNS_AT)),
        Err(PacketError::SignatureTooLarge)
    );
}

#[test]
fn a_reason_for_declining_or_voiding_has_at_most_1000_characters() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-10T19:26:47Z");
    let too_long = "r".repeat(1001);
    let longest = format!("  {}  ", "r".repeat(1000));

    assert_eq!(
        decline_packet(&packet, SARAH, &too_long, now),
        Err(PacketError::Invalid("the reason is too long"))
    );
    assert_eq!(
        void_packet(&packet, &too_long, now),
        Err(PacketError::Invalid("the reason is too long"))
    );
    let declined = decline_packet(&packet, SARAH, &longest, now).unwrap();
    assert_eq!(
        declined.recipient(SARAH).unwrap().decline_reason,
        Some("r".repeat(1000))
    );
    let voided = void_packet(&packet, &longest, now).unwrap();
    assert_eq!(voided.void_reason, Some("r".repeat(1000)));
}

#[test]
fn a_document_is_replaced_only_if_the_packet_has_it_and_lacks_the_revision() {
    let packet = sent_of(acme_input());
    let now = at("2026-11-11T10:00:00Z");
    let revision = PacketDocument {
        id: DocumentId(Uuid::from_u128(0xD3)),
        name: "Master Services Agreement".to_owned(),
        page_count: 14,
        source: DocumentSource::Upload,
        converted_from: None,
        sha256: "c".repeat(64),
    };
    let mut order_form_again = revision.clone();
    order_form_again.id = ORDER_FORM;

    assert_eq!(
        replace_document(&packet, DocumentId(Uuid::from_u128(0xD9)), revision, now),
        Err(PacketError::Invalid("the document is not on the packet"))
    );
    assert_eq!(
        replace_document(&packet, MSA, order_form_again, now),
        Err(PacketError::Invalid(
            "the replacement is already on the packet"
        ))
    );
}

#[test]
fn a_mark_must_be_a_png_or_jpeg_that_decodes() {
    let packet = sent_of(acme_input());
    let refused = [
        // An SVG can carry anything; an empty image prints as nothing.
        "data:image/svg+xml;base64,PHN2Zy8+",
        "data:image/png;base64,",
        "data:image/png;base64,not base64 at all",
        "data:image/png,iVBORw0KGgo=",
    ];

    for data_url in refused {
        let mut input = signing([(SARAH_TITLE, text("VP, Operations"))]);
        input.signature = AdoptedSignature::Image {
            data_url: data_url.to_owned(),
        };

        assert_eq!(
            sign_as(&packet, SARAH, &input, at(SARAH_SIGNS_AT)),
            Err(PacketError::Invalid(
                "a signature image is not a PNG or JPEG"
            )),
            "{data_url}"
        );
    }

    let mut jpeg = signing([(SARAH_TITLE, text("VP, Operations"))]);
    jpeg.signature = AdoptedSignature::Image {
        data_url: "data:image/jpeg;base64,/9j/4AAQ".to_owned(),
    };
    assert!(sign_as(&packet, SARAH, &jpeg, at(SARAH_SIGNS_AT)).is_ok());
}

#[test]
fn names_and_titles_cannot_carry_control_characters() {
    let mut titled = acme_input();
    titled.title = "Acme MSA\r\nBcc: someone@example.com".to_owned();
    assert!(matches!(
        create_draft(titled, at(crate::domain::lifecycle::fixtures::CREATED_AT)),
        Err(PacketError::Invalid(_))
    ));

    let mut named = acme_input();
    named.recipients[0].name = "Sarah\u{0}Chen".to_owned();
    assert!(matches!(
        create_draft(named, at(crate::domain::lifecycle::fixtures::CREATED_AT)),
        Err(PacketError::Invalid(_))
    ));
}
