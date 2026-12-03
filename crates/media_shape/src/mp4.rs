//! ISO base media files (MP4, MOV, M4A): the frame size and length the
//! movie box records.

use super::PixelSize;
use nom::IResult;
use nom::Parser as _;
use nom::bytes::complete::take;
use nom::number::complete::{be_i32, be_u8, be_u24, be_u32, be_u64};

#[cfg(test)]
mod test;

/// The most bytes a box header takes: size, type and a 64-bit size.
pub const MAX_HEADER_LEN: usize = 16;

/// What the movie box records. Unknown parts stay `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Movie {
    /// The first visual track's frame as displayed (rotation applied).
    pub size: Option<PixelSize>,
    /// Length in whole seconds.
    pub seconds: Option<u32>,
}

/// How far a box runs from its start, header included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxExtent {
    /// This many bytes.
    Bytes(u64),
    /// To the end of the file.
    ToEnd,
}

/// One box's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoxHeader {
    /// The box's four-letter type, such as `moov`.
    pub kind: [u8; 4],
    /// Bytes the header takes, 8 or 16.
    pub header_len: u8,
    /// How far the box runs.
    pub extent: BoxExtent,
}

impl BoxHeader {
    /// Whether this is the movie box, which holds the movie's metadata.
    pub fn is_movie(&self) -> bool {
        &self.kind == b"moov"
    }
}

/// The header of the box at the start of `bytes`, or `None` when `bytes`
/// holds less than a whole header or the header is malformed (a size smaller
/// than the header itself).
pub fn box_header(bytes: &[u8]) -> Option<BoxHeader> {
    header(bytes).ok().map(|(_, header)| header)
}

fn header(input: &[u8]) -> IResult<&[u8], BoxHeader> {
    let (input, size) = be_u32(input)?;
    let (input, kind) = take(4usize).parse(input)?;
    let kind: [u8; 4] = kind.try_into().unwrap_or_default();
    let malformed =
        || nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Verify));
    match size {
        0 => Ok((
            input,
            BoxHeader {
                kind,
                header_len: 8,
                extent: BoxExtent::ToEnd,
            },
        )),
        1 => {
            let (input, large) = be_u64(input)?;
            if large < 16 {
                return Err(malformed());
            }
            Ok((
                input,
                BoxHeader {
                    kind,
                    header_len: 16,
                    extent: BoxExtent::Bytes(large),
                },
            ))
        }
        size if size < 8 => Err(malformed()),
        size => Ok((
            input,
            BoxHeader {
                kind,
                header_len: 8,
                extent: BoxExtent::Bytes(u64::from(size)),
            },
        )),
    }
}

/// One whole box inside `input`: its type and payload. A box that claims
/// more bytes than `input` holds is not whole.
fn whole_box(input: &[u8]) -> IResult<&[u8], ([u8; 4], &[u8])> {
    let (rest, header) = header(input)?;
    let payload_len = match header.extent {
        BoxExtent::ToEnd => rest.len(),
        BoxExtent::Bytes(len) => {
            usize::try_from(len - u64::from(header.header_len)).unwrap_or(usize::MAX)
        }
    };
    let (rest, payload) = take(payload_len).parse(rest)?;
    Ok((rest, (header.kind, payload)))
}

/// The payloads of the boxes of type `kind` directly inside `input`.
pub(crate) fn children<'file>(
    input: &'file [u8],
    kind: &[u8; 4],
) -> impl Iterator<Item = &'file [u8]> {
    let mut rest = input;
    std::iter::from_fn(move || {
        let (next, found) = whole_box(rest).ok()?;
        rest = next;
        Some(found)
    })
    .filter(move |(child, _)| child == kind)
    .map(|(_, payload)| payload)
}

/// What a whole file's movie box records.
pub fn movie(file: &[u8]) -> Movie {
    children(file, b"moov")
        .next()
        .map(moov_movie)
        .unwrap_or_default()
}

/// What a movie box records, given its payload (the bytes after its header).
pub fn moov_movie(moov: &[u8]) -> Movie {
    let seconds = children(moov, b"mvhd")
        .next()
        .and_then(|header| mvhd(header).ok())
        .and_then(|(_, seconds)| seconds);
    let size = children(moov, b"trak")
        .flat_map(|track| children(track, b"tkhd"))
        .find_map(|header| tkhd(header).ok().and_then(|(_, size)| size));
    Movie { size, seconds }
}

/// Movie header: length in seconds.
fn mvhd(input: &[u8]) -> IResult<&[u8], Option<u32>> {
    let (input, version) = be_u8(input)?;
    let (input, _flags) = be_u24(input)?;
    let (input, (timescale, duration)) = if version == 1 {
        let (input, _times) = take(16usize).parse(input)?;
        let (input, timescale) = be_u32(input)?;
        let (input, duration) = be_u64(input)?;
        (input, (timescale, duration))
    } else {
        let (input, _times) = take(8usize).parse(input)?;
        let (input, timescale) = be_u32(input)?;
        let (input, duration) = be_u32(input)?;
        (input, (timescale, u64::from(duration)))
    };
    let seconds = (timescale > 0)
        .then(|| (duration as f64 / f64::from(timescale)).round())
        .filter(|seconds| *seconds >= 0.0 && *seconds <= f64::from(u32::MAX))
        .map(|seconds| seconds as u32);
    Ok((input, seconds))
}

/// Track header: the displayed frame (rotation applied), or `None` for a
/// track with no picture, such as audio.
fn tkhd(input: &[u8]) -> IResult<&[u8], Option<PixelSize>> {
    let (input, version) = be_u8(input)?;
    let (input, _flags) = be_u24(input)?;
    // Times, track id, reserved, duration.
    let (input, _) = take(if version == 1 { 32usize } else { 20usize }).parse(input)?;
    // Reserved, layer, alternate group, volume, reserved.
    let (input, _) = take(16usize).parse(input)?;
    let (input, a) = be_i32(input)?;
    let (input, b) = be_i32(input)?;
    let (input, _) = take(28usize).parse(input)?;
    let (input, width) = be_u32(input)?;
    let (input, height) = be_u32(input)?;
    // 16.16 fixed point.
    let Some(size) = PixelSize::new(width >> 16, height >> 16) else {
        return Ok((input, None));
    };
    // A quarter turn shows the frame on its side.
    let turned = a == 0 && b != 0;
    Ok((input, Some(if turned { size.turned() } else { size })))
}
