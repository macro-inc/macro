use opc_core::ContentType;

use super::{
    BlockId, DOCUMENT_CONTENT_TYPE, DOCUMENT_MACRO_CONTENT_TYPE, HeadingLevel,
    TEMPLATE_CONTENT_TYPE, TEMPLATE_MACRO_CONTENT_TYPE, TextFormatMask, is_word_content_type,
};

#[test]
fn block_id_validation_rejects_empty_whitespace_control_and_delimiters() {
    assert!(BlockId::parse("b1").is_ok());
    assert!(BlockId::parse("para_intro-01").is_ok());
    assert!(BlockId::parse("").is_err());
    assert!(BlockId::parse("b 1").is_err());
    assert!(BlockId::parse("b\t1").is_err());
    assert!(BlockId::parse("b\x001").is_err());
    assert!(BlockId::parse("b/1").is_err());
    assert!(BlockId::parse("b\\1").is_err());
    assert!(BlockId::parse("b|1").is_err());
}

#[test]
fn heading_level_enforces_1_through_6_and_maps_tags_and_styles() {
    assert!(HeadingLevel::new(0).is_err());
    assert!(HeadingLevel::new(7).is_err());
    for lvl in 1..=6 {
        let h = HeadingLevel::new(lvl).expect("valid heading level");
        assert_eq!(h.get(), lvl);
        assert_eq!(h.lexical_tag(), format!("h{lvl}"));
        assert_eq!(h.wml_style_id(), format!("Heading{lvl}"));
    }
}

#[test]
fn text_format_mask_matches_exact_lexical_bitflags() {
    assert_eq!(TextFormatMask::NONE.bits(), 0);
    assert_eq!(TextFormatMask::BOLD.bits(), 1);
    assert_eq!(TextFormatMask::ITALIC.bits(), 2);
    assert_eq!(TextFormatMask::STRIKETHROUGH.bits(), 4);
    assert_eq!(TextFormatMask::UNDERLINE.bits(), 8);
    assert_eq!(TextFormatMask::CODE.bits(), 16);
    assert_eq!(TextFormatMask::SUBSCRIPT.bits(), 32);
    assert_eq!(TextFormatMask::SUPERSCRIPT.bits(), 64);

    let combined = TextFormatMask::BOLD | TextFormatMask::ITALIC | TextFormatMask::CODE;
    assert_eq!(combined.bits(), 19);
    assert!(combined.contains(TextFormatMask::BOLD));
    assert!(combined.contains(TextFormatMask::CODE));
    assert!(!combined.contains(TextFormatMask::UNDERLINE));

    assert!(TextFormatMask::from_bits(127).is_some());
    assert!(TextFormatMask::from_bits(128).is_none());
    assert_eq!(TextFormatMask::from_bits_truncate(255).bits(), 127);
}

#[test]
fn word_content_type_classifier_accepts_docx_docm_dotx_dotm_only() {
    for ct in [
        DOCUMENT_CONTENT_TYPE,
        DOCUMENT_MACRO_CONTENT_TYPE,
        TEMPLATE_CONTENT_TYPE,
        TEMPLATE_MACRO_CONTENT_TYPE,
    ] {
        assert!(is_word_content_type(
            &ContentType::parse(ct).expect("valid")
        ));
    }

    let pptx = ContentType::parse(
        "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
    )
    .expect("valid");
    assert!(!is_word_content_type(&pptx));
}
