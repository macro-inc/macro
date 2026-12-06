//! Images a tool shows the model during the live call only.
//!
//! A tool result may carry PNG pixels under the top-level
//! [`TRANSIENT_MEDIA_KEY`]. Whoever hands the result to a model takes them out
//! with [`take_transient_images`] and sends them as image blocks; the JSON left
//! behind (session logs, streamed results, telemetry, MCP text) keeps only
//! [`TRANSIENT_MEDIA_SHOWN_KEY`], the number of images shown. A tool that
//! wants the images found again stores them and returns references next to
//! the pixels.

use serde::Serialize;
use serde_json::Value;

/// The top-level key of a result's transient PNG images.
pub const TRANSIENT_MEDIA_KEY: &str = "transientModelMedia";

/// What replaces [`TRANSIENT_MEDIA_KEY`] once the pixels are taken: how many
/// images the model was shown with the result.
pub const TRANSIENT_MEDIA_SHOWN_KEY: &str = "imagesShownOnce";

/// Most transient images one result may carry.
pub const MAX_TRANSIENT_IMAGES: usize = 2;

/// Longest base64 text of one transient image.
pub const MAX_TRANSIENT_IMAGE_BASE64: usize = 4_000_000;

/// How every base64 PNG starts.
const PNG_BASE64_PREFIX: &str = "iVBORw0KGgo";

/// One PNG image, base64 encoded, as a tool result carries it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransientImage {
    /// Always an image.
    #[serde(rename = "type")]
    kind: TransientMediaKind,
    /// Always a PNG.
    media_type: TransientMediaType,
    /// Base64 PNG bytes.
    data: String,
}

impl TransientImage {
    /// A PNG image from its bytes.
    pub fn png(bytes: &[u8]) -> Self {
        use base64::Engine as _;
        Self {
            kind: TransientMediaKind::Image,
            media_type: TransientMediaType::Png,
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum TransientMediaKind {
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum TransientMediaType {
    #[serde(rename = "image/png")]
    Png,
}

/// A result whose transient images break the contract.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InvalidTransientMedia {
    /// More images than [`MAX_TRANSIENT_IMAGES`].
    #[error("a tool result may show the model at most {MAX_TRANSIENT_IMAGES} images")]
    TooMany,
    /// Not a list of bounded base64 PNG images.
    #[error("invalid transient tool image")]
    Invalid,
}

/// Takes the transient images out of a tool result, leaving the count shown
/// in their place, and returns their base64 PNG data in order. A result
/// without them (or not an object) is left as it is.
pub fn take_transient_images(value: &mut Value) -> Result<Vec<String>, InvalidTransientMedia> {
    let Some(object) = value.as_object_mut() else {
        return Ok(Vec::new());
    };
    let Some(media) = object.remove(TRANSIENT_MEDIA_KEY) else {
        return Ok(Vec::new());
    };
    let Value::Array(images) = media else {
        return Err(InvalidTransientMedia::Invalid);
    };
    if images.len() > MAX_TRANSIENT_IMAGES {
        return Err(InvalidTransientMedia::TooMany);
    }
    let data = images
        .into_iter()
        .map(|image| {
            let Value::Object(mut image) = image else {
                return Err(InvalidTransientMedia::Invalid);
            };
            let Some(Value::String(data)) = image.remove("data") else {
                return Err(InvalidTransientMedia::Invalid);
            };
            let valid = image.get("type").and_then(Value::as_str) == Some("image")
                && image.get("mediaType").and_then(Value::as_str) == Some("image/png")
                && data.len() <= MAX_TRANSIENT_IMAGE_BASE64
                && data.starts_with(PNG_BASE64_PREFIX)
                && is_png_base64(&data);
            valid.then_some(data).ok_or(InvalidTransientMedia::Invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    object.insert(TRANSIENT_MEDIA_SHOWN_KEY.to_owned(), data.len().into());
    Ok(data)
}

/// Whether `data` is well-formed base64 of bytes that start like a PNG, so a
/// provider never receives an image block it cannot decode.
fn is_png_base64(data: &str) -> bool {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .is_ok_and(|bytes| bytes.starts_with(PNG_SIGNATURE))
}

/// How every PNG file starts.
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Removes any transient pixels from a result that leaves the live call,
/// keeping the count of images in their place.
pub fn strip_transient_images(value: &mut Value) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let Some(media) = object.remove(TRANSIENT_MEDIA_KEY) else {
        return;
    };
    let shown = media.as_array().map_or(0, Vec::len);
    object.insert(TRANSIENT_MEDIA_SHOWN_KEY.to_owned(), shown.into());
}

/// Whether a stored or streamed result showed the model transient images
/// that are not kept with it.
pub fn showed_transient_images(value: &Value) -> bool {
    value
        .get(TRANSIENT_MEDIA_SHOWN_KEY)
        .and_then(Value::as_u64)
        .is_some_and(|shown| shown > 0)
}

#[cfg(test)]
mod test;
