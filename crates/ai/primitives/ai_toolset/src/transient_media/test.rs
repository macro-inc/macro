use super::*;
use serde_json::json;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn result_with(images: Vec<TransientImage>) -> Value {
    let mut value = json!({ "slides": [3, 4] });
    value[TRANSIENT_MEDIA_KEY] = serde_json::to_value(images).expect("images serialize");
    value
}

#[test]
fn taking_images_returns_their_data_and_leaves_the_count() {
    let mut value = result_with(vec![TransientImage::png(PNG), TransientImage::png(PNG)]);

    let images = take_transient_images(&mut value).expect("valid images");

    assert_eq!(images.len(), 2);
    assert!(images[0].starts_with("iVBORw0KGgo"));
    assert_eq!(value, json!({ "slides": [3, 4], "imagesShownOnce": 2 }));
    assert!(showed_transient_images(&value));
}

#[test]
fn a_result_without_images_is_unchanged() {
    let mut value = json!({ "slides": [1] });

    assert_eq!(take_transient_images(&mut value), Ok(Vec::new()));
    assert_eq!(value, json!({ "slides": [1] }));
    assert!(!showed_transient_images(&value));
}

#[test]
fn more_images_than_the_cap_are_refused() {
    let mut value = result_with(vec![TransientImage::png(PNG); 3]);

    assert_eq!(
        take_transient_images(&mut value),
        Err(InvalidTransientMedia::TooMany)
    );
}

#[test]
fn non_png_or_url_data_is_refused() {
    let mut value = json!({
        "transientModelMedia": [{ "type": "image", "mediaType": "image/png", "data": "https://example.com/a.png" }]
    });

    assert_eq!(
        take_transient_images(&mut value),
        Err(InvalidTransientMedia::Invalid)
    );
}

#[test]
fn stripping_removes_pixels_and_keeps_the_count() {
    let mut value = result_with(vec![TransientImage::png(PNG)]);

    strip_transient_images(&mut value);

    assert_eq!(value, json!({ "slides": [3, 4], "imagesShownOnce": 1 }));
}

#[test]
fn malformed_base64_is_refused() {
    let mut value = json!({
        "transientModelMedia": [{ "type": "image", "mediaType": "image/png", "data": "iVBORw0KGgo!!not base64" }]
    });

    assert_eq!(
        take_transient_images(&mut value),
        Err(InvalidTransientMedia::Invalid)
    );
}
