use opc_core::ContentType;

use super::{
    MAX_OOXML_SLIDE_ID, MIN_OOXML_SLIDE_ID, PRESENTATION_CONTENT_TYPE, ParagraphIndex, ShapeId,
    SlideId, SlideOrderKey, is_presentation_content_type,
};

#[test]
fn slide_id_validation() {
    assert_eq!(
        SlideId::parse("256").expect("valid").ooxml_numeric_id(),
        Some(256)
    );
    assert_eq!(
        SlideId::parse("0900").expect("valid").ooxml_numeric_id(),
        None
    );
    assert_eq!(
        SlideId::parse("+900").expect("valid").ooxml_numeric_id(),
        None
    );
    assert_eq!(
        SlideId::from_ooxml_id(MIN_OOXML_SLIDE_ID)
            .expect("min")
            .as_str(),
        "256"
    );
    assert!(SlideId::from_ooxml_id(MAX_OOXML_SLIDE_ID).is_ok());
    assert!(SlideId::from_ooxml_id(255).is_err());
    assert!(SlideId::from_ooxml_id(MAX_OOXML_SLIDE_ID + 1).is_err());

    assert!(SlideId::parse("").is_err());
    assert!(SlideId::parse("has space").is_err());
    assert!(SlideId::parse("bad/slash").is_err());
    assert!(SlideId::parse("bad|pipe").is_err());
    assert!(SlideId::parse("slide-custom_1").is_ok());
}

#[test]
fn shape_id_validation() {
    assert_eq!(ShapeId::parse("4").expect("valid").as_str(), "4");
    assert_eq!(ShapeId::parse("4~2").expect("valid").as_str(), "4~2");
    assert!(ShapeId::parse("").is_err());
    assert!(ShapeId::parse("a b").is_err());
    assert!(ShapeId::parse("a|b").is_err());
}

#[test]
fn order_key_fractional_bisection_stays_strictly_ordered() {
    let initial = SlideOrderKey::keys_between(None, None, 10);
    assert_eq!(initial.len(), 10);
    for pair in initial.windows(2) {
        assert!(pair[0] < pair[1], "{} should be < {}", pair[0], pair[1]);
    }

    // Repeatedly bisect between adjacent keys to verify arbitrary insertion depth.
    let mut low = initial[0].clone();
    let high = initial[1].clone();
    for _ in 0..40 {
        let mid = SlideOrderKey::between(Some(&low), Some(&high));
        assert!(low < mid && mid < high, "expected {low} < {mid} < {high}");
        assert!(SlideOrderKey::parse(mid.as_str()).is_ok());
        low = mid;
    }

    assert!(SlideOrderKey::parse("").is_err());
    assert!(SlideOrderKey::parse("a0").is_err());
    assert!(SlideOrderKey::parse("bad-char").is_err());
}

#[test]
fn presentation_content_type_detection() {
    let pptx = ContentType::parse(PRESENTATION_CONTENT_TYPE).expect("valid");
    assert!(is_presentation_content_type(&pptx));

    let docx = ContentType::parse(
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    )
    .expect("valid");
    assert!(!is_presentation_content_type(&docx));
    assert_eq!(ParagraphIndex::from(3).get(), 3);
}
