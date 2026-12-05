use super::*;
use ai_toolset::schema::generate_validated_input_schema;

#[test]
fn presentation_tools_have_valid_model_schemas() {
    let read = generate_validated_input_schema::<ReadPresentation>().unwrap();
    assert_eq!(read.name, "ReadPresentation");
    let edit = generate_validated_input_schema::<EditPresentation>().unwrap();
    assert_eq!(edit.name, "EditPresentation");
    // Every operation is offered to the model, inlined into one schema: the
    // common ones in full, the rest by name (DescribeEditOperations has their
    // fields).
    let schema = serde_json::to_string(&edit.schema).unwrap();
    for op in [
        "setText",
        "formatText",
        "addShape",
        "addSlide",
        "setCellText",
        "setNotes",
        "setAnimations",
        "addAnimation",
        "removeAnimations",
        "cropPicture",
        "formatPicture",
        "setShapeEffects",
    ] {
        assert!(schema.contains(&format!("\"{op}\"")), "{op} missing");
    }
    assert!(!schema.contains("$ref"));
    let animation = operations::describe(&["setAnimations".to_owned()]);
    assert!(
        animation.operations["setAnimations"]
            .to_string()
            .contains("untilNextClick")
    );
}

/// Strict-mode providers send `null` for each optional field; the operations
/// must read those as omitted.
#[test]
fn strict_mode_calls_deserialize() {
    let call: EditPresentation = serde_json::from_value(serde_json::json!({
        "documentId": "019fd3b9-3c6c-7c05-89c2-a27f01218140",
        "operations": [
            {"op": "setTransform", "slide": 256, "shape": 2, "x": 72.0, "y": null, "w": null,
             "h": null, "rotation": null, "flipH": null, "flipV": null},
            {"op": "addShape", "slide": 256, "x": 10, "y": 10, "w": 200, "h": 40,
             "shape": {"kind": "textBox", "text": null}},
            {"op": "addSlide", "layout": "Title Only", "after": null, "title": "Risks", "body": null},
            {"op": "formatText", "slide": 256, "shape": 2, "cell": null, "start": null, "end": null,
             "props": {"bold": true, "italic": null, "underline": null, "strike": null, "size": 28,
                       "color": "1F4E79", "font": null, "highlight": null, "baseline": null, "link": null}},
            {"op": "setHeaderFooter", "slides": null, "slideNumber": true, "date": null,
             "dateText": null, "dateFormat": null, "footer": null, "footerText": null,
             "notOnTitle": null},
            {"op": "setSlideSize", "width": 720, "height": 540, "scale": null},
            {"op": "removeSection", "id": "{2B5E5A3C-1A8D-4C4E-9F0B-6E2D9A7C1F01}",
             "deleteSlides": null}
        ]
    }))
    .unwrap();
    assert_eq!(call.operations.len(), 7);
}

/// The picture and effect operations read strict-mode `null`s as "keep".
#[test]
fn strict_mode_picture_and_effect_calls_deserialize() {
    let call: EditPresentation = serde_json::from_value(serde_json::json!({
        "documentId": "019fd3b9-3c6c-7c05-89c2-a27f01218140",
        "operations": [
            {"op": "cropPicture", "slide": 256, "shape": 3, "left": 0.1, "top": null,
             "right": null, "bottom": null, "mode": null},
            {"op": "formatPicture", "slide": 256, "shapes": [3], "brightness": null,
             "contrast": null, "recolor": "sepia", "transparency": null, "reset": null},
            {"op": "setShapeEffects", "slide": 256, "shapes": [3], "shadow": "outerBottom",
             "glow": {"color": "accent1", "sizePt": 8, "transparency": null},
             "softEdge": null, "reflection": null},
            {"op": "formatText", "slide": 256, "shape": 2, "cell": null, "start": null, "end": null,
             "props": {"bold": null, "italic": null, "underline": null, "strike": null, "size": null,
                       "color": null, "font": null, "highlight": null, "baseline": null, "link": null,
                       "shadow": {"preset": "outerBottomRight", "color": null, "transparency": null,
                                  "sizePct": null, "blurPt": null, "distancePt": null, "angleDeg": null},
                       "glow": null}}
        ]
    }))
    .unwrap();
    let EditOp::SetShapeEffects {
        shadow, soft_edge, ..
    } = &call.operations[2]
    else {
        panic!("{:?}", call.operations[2]);
    };
    assert!(matches!(shadow, Some(pptx_engine::edit::EffectSpec::Preset(p)) if p == "outerBottom"));
    assert!(soft_edge.is_none());
}

#[test]
fn unknown_operations_and_properties_are_rejected() {
    let bad_op = serde_json::from_value::<EditPresentation>(serde_json::json!({
        "documentId": "d", "operations": [{"op": "runMacro", "code": "x"}]
    }));
    assert!(bad_op.is_err());
    let bad_prop = serde_json::from_value::<EditPresentation>(serde_json::json!({
        "documentId": "d",
        "operations": [{"op": "formatText", "slide": 256, "shape": 2, "props": {"fontColor": "FF0000"}}]
    }));
    assert!(bad_prop.is_err());
}

#[test]
fn render_presentation_has_a_valid_model_schema() {
    let render = generate_validated_input_schema::<RenderPresentation>().unwrap();
    assert_eq!(render.name, "RenderPresentation");
}

#[test]
fn an_edit_result_carries_image_references_and_transient_pixels() {
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    let (preview, pixels) = slide_images(crate::domain::presentation::RenderedSlides {
        slide_count: 9,
        images: vec![crate::domain::presentation::RenderedImage {
            file_id: "file-0".into(),
            slides: vec![2],
            width: 1568,
            height: 882,
            png,
        }],
        omitted: vec![],
    });
    let response = EditPresentationResponse {
        outcome: PresentationEditOutcome {
            document_id: "d".into(),
            created: vec![],
            structure_changed: false,
            changed_slides: "Slide 2".into(),
        },
        preview: Some(preview),
        transient_model_media: pixels,
    };

    let mut json = serde_json::to_value(&response).unwrap();
    let images = ai_toolset::transient_media::take_transient_images(&mut json).unwrap();

    assert_eq!(images, vec!["iVBORw0KGgo=".to_owned()]);
    assert_eq!(
        json,
        serde_json::json!({
            "documentId": "d",
            "created": [],
            "structureChanged": false,
            "changedSlides": "Slide 2",
            "preview": {
                "slideCount": 9,
                "images": [{ "fileId": "file-0", "slides": [2], "width": 1568, "height": 882 }],
                "omitted": [],
            },
            "imagesShownOnce": 1,
        })
    );
}

#[test]
fn a_render_never_makes_more_images_than_a_result_may_show() {
    assert_eq!(
        crate::domain::presentation::MAX_IMAGES,
        ai_toolset::transient_media::MAX_TRANSIENT_IMAGES
    );
}
