//! Pixel size and length of a media file, read from its headers.
//!
//! Callers that hold the whole file use [`image_size`] and [`mp4::movie`].
//! Callers reading a remote file in ranges walk its top-level boxes with
//! [`mp4::box_header`] and read only the `moov` box, which
//! [`mp4::moov_movie`] measures. Matroska and WebM keep their tracks near the
//! start, which [`matroska::matroska_size`] reads. HEIF and AVIF photos are
//! images: [`image_size`] reads them.
#![deny(missing_docs)]

mod heif;
mod image_size;
pub mod matroska;
pub mod mp4;
mod opus;

pub use image_size::image_size;
pub use opus::opus_seconds;

/// The size a file is shown at, in pixels. Both sides are at least 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelSize {
    /// Width as displayed.
    pub width: u32,
    /// Height as displayed.
    pub height: u32,
}

impl PixelSize {
    /// A size with both sides positive, or `None`.
    pub fn new(width: u32, height: u32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self { width, height })
    }

    /// The same frame turned a quarter turn.
    #[must_use]
    pub fn turned(self) -> Self {
        Self {
            width: self.height,
            height: self.width,
        }
    }
}
