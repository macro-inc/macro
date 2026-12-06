use super::*;
use image::ImageEncoder as _;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbImage::new(width, height)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

/// A big-endian TIFF block holding only an EXIF orientation.
fn exif_orientation(value: u16) -> Vec<u8> {
    let mut exif = b"MM\0\x2a\0\0\0\x08".to_vec();
    exif.extend_from_slice(&1u16.to_be_bytes());
    exif.extend_from_slice(&0x0112u16.to_be_bytes());
    exif.extend_from_slice(&3u16.to_be_bytes());
    exif.extend_from_slice(&1u32.to_be_bytes());
    exif.extend_from_slice(&value.to_be_bytes());
    exif.extend_from_slice(&[0, 0]);
    exif.extend_from_slice(&0u32.to_be_bytes());
    exif
}

fn jpeg(width: u32, height: u32, orientation: Option<u16>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
    if let Some(orientation) = orientation {
        encoder
            .set_exif_metadata(exif_orientation(orientation))
            .unwrap();
    }
    let image = image::RgbImage::new(width, height);
    encoder
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    bytes
}

#[test]
fn an_image_has_its_pixel_size() {
    assert_eq!(image_size(&png(640, 480)), PixelSize::new(640, 480));
    assert_eq!(image_size(&jpeg(64, 32, None)), PixelSize::new(64, 32));
}

#[test]
fn a_photo_taken_sideways_is_measured_as_shown() {
    // EXIF 6: the camera was turned a quarter clockwise.
    assert_eq!(image_size(&jpeg(64, 32, Some(6))), PixelSize::new(32, 64));
    // EXIF 3: upside down, same frame.
    assert_eq!(image_size(&jpeg(64, 32, Some(3))), PixelSize::new(64, 32));
}

#[test]
fn the_start_of_a_file_is_enough() {
    let file = png(1200, 900);
    assert_eq!(image_size(&file[..64]), PixelSize::new(1200, 900));
}

#[test]
fn unreadable_bytes_have_no_size() {
    assert_eq!(image_size(b"not really an image"), None);
    assert_eq!(image_size(&[]), None);
}
