//! Reads the displayed size of uploaded images and videos from the static
//! file distribution, a range at a time, so a large video is never
//! downloaded whole.

use crate::domain::ports::{StaticMediaKind, StaticMediaSize, StaticMediaSizes};
use media_shape::PixelSize;
use media_shape::matroska;
use media_shape::mp4::{self, BoxExtent};
use rootcause::Report;
use rootcause::compat::IntoRootcause as _;
use static_file_service_client::StaticFileServiceClient;
use static_file_service_client::read_range::FileRange;
use std::time::Duration;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// An image's headers sit in its first bytes; EXIF blocks are at most 64 KiB.
const IMAGE_PREFIX: u64 = 256 * 1024;
/// The most bytes read to find an image's size when its prefix isn't enough
/// (a TIFF whose directory follows its pixels). Ten such images in one
/// message stay under 100 MiB of reads.
const IMAGE_MAX: u64 = 8 * 1024 * 1024;
/// Bytes read at a time while walking a video's top-level boxes.
const BOX_CHUNK: u64 = 64 * 1024;
/// A Matroska or WebM file's tracks follow its short header elements.
const MATROSKA_PREFIX: u64 = 1024 * 1024;
/// Top-level boxes walked before giving up on finding the movie box.
const MAX_BOXES: u8 = 32;
/// The largest movie box read. Hours of video stay well under it.
const MOOV_MAX: u64 = 16 * 1024 * 1024;
/// How long a message waits for one file's size.
const MEASURE_TIMEOUT: Duration = Duration::from_secs(5);

/// Measures uploads through the static file service client. Build the client
/// with a timeout, since this runs while a message is being sent.
#[derive(Clone)]
pub struct StaticFileMediaSizes {
    files: StaticFileServiceClient,
}

impl StaticFileMediaSizes {
    /// Measure files read through `files`.
    pub fn new(files: StaticFileServiceClient) -> Self {
        Self { files }
    }

    async fn read(&self, file_id: &str, start: u64, len: u64) -> Result<FileRange, Report> {
        self.files
            .read_file_range(file_id, start, len)
            .await
            .map_err(|error| error.into_rootcause())
    }

    async fn image_size(&self, file_id: &str) -> Result<Option<PixelSize>, Report> {
        let prefix = self.read(file_id, 0, IMAGE_PREFIX).await?;
        if let Some(size) = media_shape::image_size(&prefix.bytes) {
            return Ok(Some(size));
        }
        let longer = prefix
            .total_len
            .filter(|len| *len > prefix.bytes.len() as u64 && *len <= IMAGE_MAX);
        let Some(len) = longer else {
            return Ok(None);
        };
        let whole = self.read(file_id, 0, len).await?;
        Ok(media_shape::image_size(&whole.bytes))
    }

    /// Walk the top-level boxes to the movie box, which a camera often
    /// writes after the media data, and read only that box. Matroska and
    /// WebM are measured from their first bytes.
    async fn video_size(&self, file_id: &str) -> Result<Option<PixelSize>, Report> {
        let mut chunk = self.read(file_id, 0, BOX_CHUNK).await?;
        if matroska::is_matroska(&chunk.bytes) {
            if let Some(size) = matroska::matroska_size(&chunk.bytes) {
                return Ok(Some(size));
            }
            if (chunk.bytes.len() as u64) < BOX_CHUNK {
                return Ok(None);
            }
            let prefix = self.read(file_id, 0, MATROSKA_PREFIX).await?;
            return Ok(matroska::matroska_size(&prefix.bytes));
        }
        let mut chunk_start = 0;
        let mut offset = 0;
        for _ in 0..MAX_BOXES {
            let within = usize::try_from(offset - chunk_start).unwrap_or(usize::MAX);
            if within.saturating_add(mp4::MAX_HEADER_LEN) > chunk.bytes.len()
                && chunk.bytes.len() as u64 == BOX_CHUNK
            {
                chunk = self.read(file_id, offset, BOX_CHUNK).await?;
                chunk_start = offset;
            }
            let within = usize::try_from(offset - chunk_start).unwrap_or(usize::MAX);
            let Some(header) = chunk.bytes.get(within..).and_then(mp4::box_header) else {
                return Ok(None);
            };
            let box_len = match header.extent {
                BoxExtent::Bytes(len) => Some(len),
                BoxExtent::ToEnd => chunk.total_len.and_then(|total| total.checked_sub(offset)),
            };
            if !header.is_movie() {
                match box_len {
                    Some(len) => offset = offset.saturating_add(len),
                    None => return Ok(None),
                }
                continue;
            }
            let header_len = u64::from(header.header_len);
            // A file that ends inside the movie box's header has no movie.
            let Some(payload_len) =
                box_len.map_or(Some(MOOV_MAX), |len| len.checked_sub(header_len))
            else {
                return Ok(None);
            };
            if payload_len > MOOV_MAX {
                return Ok(None);
            }
            let payload_start = offset.saturating_add(header_len);
            let in_chunk = usize::try_from(payload_start - chunk_start)
                .ok()
                .zip(usize::try_from(payload_len).ok())
                .and_then(|(from, len)| chunk.bytes.get(from..from.checked_add(len)?));
            let movie = match in_chunk {
                Some(payload) => mp4::moov_movie(payload),
                None => {
                    mp4::moov_movie(&self.read(file_id, payload_start, payload_len).await?.bytes)
                }
            };
            return Ok(movie.size);
        }
        Ok(None)
    }
}

#[async_trait::async_trait]
impl StaticMediaSizes for StaticFileMediaSizes {
    #[tracing::instrument(
        name = "messages.measure_attachment",
        skip(self),
        fields(media.measured = tracing::field::Empty),
        err
    )]
    async fn size(
        &self,
        kind: StaticMediaKind,
        file_id: Uuid,
    ) -> Result<Option<StaticMediaSize>, Report> {
        let file_id = file_id.to_string();
        let measure = async {
            match kind {
                StaticMediaKind::Image => self.image_size(&file_id).await,
                StaticMediaKind::Video => self.video_size(&file_id).await,
            }
        };
        let size = tokio::time::timeout(MEASURE_TIMEOUT, measure)
            .await
            .map_err(|_| rootcause::report!("measuring the attachment timed out"))??;
        tracing::Span::current().record("media.measured", size.is_some());
        Ok(size.map(|size| StaticMediaSize {
            width: size.width,
            height: size.height,
        }))
    }
}
