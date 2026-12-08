use super::PixelSize;
use image::ImageDecoder as _;
use image::metadata::Orientation;

#[cfg(test)]
mod test;

/// The size an image is shown at: its pixel size with its EXIF orientation
/// applied, as browsers draw it. `None` when the format is unknown or the
/// headers can't be read. HEIF and AVIF (HEIC photos) are read from their
/// `meta` box; `bytes` may be just the start of the file, as long
/// as the headers are in it.
pub fn image_size(bytes: &[u8]) -> Option<PixelSize> {
    decoded_size(bytes).or_else(|| super::heif::heif_size(bytes))
}

fn decoded_size(bytes: &[u8]) -> Option<PixelSize> {
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (width, height) = decoder.dimensions();
    let size = PixelSize::new(width, height)?;
    // An orientation that can't be read leaves the image as stored.
    Some(match decoder.orientation() {
        Ok(
            Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH,
        ) => size.turned(),
        Ok(
            Orientation::NoTransforms
            | Orientation::Rotate180
            | Orientation::FlipHorizontal
            | Orientation::FlipVertical,
        )
        | Err(_) => size,
    })
}
