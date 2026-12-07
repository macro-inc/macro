//! Pixel size and length of a file someone sends from Macro, read from its
//! headers so the timeline and recipients' phones can reserve space for it.

use super::models::MediaKind;
use super::models::MediaShape;

/// Whatever the file's headers say; unknown parts stay `None`.
pub fn measure(kind: MediaKind, mime: &str, bytes: &[u8]) -> MediaShape {
    match kind {
        MediaKind::Image => {
            let size = media_shape::image_size(bytes);
            MediaShape {
                width: size.map(|size| size.width),
                height: size.map(|size| size.height),
                duration_seconds: None,
            }
        }
        MediaKind::Video => {
            let movie = media_shape::mp4::movie(bytes);
            MediaShape {
                width: movie.size.map(|size| size.width),
                height: movie.size.map(|size| size.height),
                duration_seconds: movie.seconds,
            }
        }
        MediaKind::Audio if mime == "audio/ogg" => MediaShape {
            duration_seconds: media_shape::opus_seconds(bytes),
            ..MediaShape::default()
        },
        MediaKind::Audio if mime == "audio/mp4" || mime == "audio/aac" => MediaShape {
            duration_seconds: media_shape::mp4::movie(bytes).seconds,
            ..MediaShape::default()
        },
        MediaKind::Audio | MediaKind::Document => MediaShape::default(),
    }
}

#[cfg(test)]
mod test;
