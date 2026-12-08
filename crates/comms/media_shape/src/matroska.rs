//! Matroska and WebM video (screen and browser recordings): the first video
//! track's size, from the `Tracks` element near the start of the file.

use super::PixelSize;
use nom::IResult;
use nom::Parser as _;
use nom::bytes::complete::take;
use nom::number::complete::be_u8;

#[cfg(test)]
mod test;

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const TRACKS: u32 = 0x1654_AE6B;
const CLUSTER: u32 = 0x1F43_B675;
const TRACK_ENTRY: u32 = 0xAE;
const TRACK_TYPE: u32 = 0x83;
const VIDEO_TRACK: u64 = 1;
const VIDEO: u32 = 0xE0;
const PIXEL_WIDTH: u32 = 0xB0;
const PIXEL_HEIGHT: u32 = 0xBA;
const DISPLAY_WIDTH: u32 = 0x54B0;
const DISPLAY_HEIGHT: u32 = 0x54BA;
const DISPLAY_UNIT: u32 = 0x54B2;
const DISPLAY_UNIT_PIXELS: u64 = 0;

/// Whether `bytes` start like a Matroska or WebM file.
pub fn is_matroska(bytes: &[u8]) -> bool {
    bytes.starts_with(&EBML.to_be_bytes())
}

/// The first video track's displayed size, or `None` when `bytes` isn't
/// Matroska or its tracks aren't in them (the media comes first).
pub fn matroska_size(bytes: &[u8]) -> Option<PixelSize> {
    let (rest, ebml) = header(bytes).ok()?;
    if ebml.id != EBML {
        return None;
    }
    let rest = rest.get(usize::try_from(ebml.size?).ok()?..)?;
    let (rest, segment) = header(rest).ok()?;
    if segment.id != SEGMENT {
        return None;
    }
    // A recording still being written leaves the segment's size unknown.
    let mut rest = match segment.size {
        Some(size) => rest.get(..usize::try_from(size).ok()?).unwrap_or(rest),
        None => rest,
    };
    loop {
        let (after, element) = header(rest).ok()?;
        match element.id {
            TRACKS => {
                let len = element.size.and_then(|size| usize::try_from(size).ok());
                let tracks = after.get(..len?)?;
                return elements(tracks)
                    .filter(|(id, _)| *id == TRACK_ENTRY)
                    .find_map(|(_, entry)| video_track(entry));
            }
            CLUSTER => return None,
            _ => rest = after.get(usize::try_from(element.size?).ok()?..)?,
        }
    }
}

fn video_track(entry: &[u8]) -> Option<PixelSize> {
    let is_video = elements(entry)
        .find(|(id, _)| *id == TRACK_TYPE)
        .is_some_and(|(_, value)| uint(value) == Some(VIDEO_TRACK));
    if !is_video {
        return None;
    }
    let video = elements(entry).find(|(id, _)| *id == VIDEO)?.1;
    let field = |wanted: u32| {
        elements(video)
            .find(|(id, _)| *id == wanted)
            .and_then(|(_, value)| uint(value))
            .and_then(|value| u32::try_from(value).ok())
    };
    let pixels = PixelSize::new(field(PIXEL_WIDTH)?, field(PIXEL_HEIGHT)?)?;
    let in_pixels = field(DISPLAY_UNIT).is_none_or(|unit| u64::from(unit) == DISPLAY_UNIT_PIXELS);
    let display = in_pixels
        .then(|| PixelSize::new(field(DISPLAY_WIDTH)?, field(DISPLAY_HEIGHT)?))
        .flatten();
    Some(display.unwrap_or(pixels))
}

/// An element's id (marker bits kept, as specs write them) and payload size
/// (`None` when unknown).
struct Header {
    id: u32,
    size: Option<u64>,
}

fn header(input: &[u8]) -> IResult<&[u8], Header> {
    let (input, (id, _)) = vint(input, 4)?;
    let (input, (size, all_ones)) = vint(input, 8)?;
    let id = u32::try_from(id.0).map_err(|_| malformed(input))?;
    Ok((
        input,
        Header {
            id,
            size: (!all_ones).then_some(size.1),
        },
    ))
}

/// A variable-length integer of at most `max_len` bytes: with its length
/// marker kept and cleared, and whether every value bit is set.
fn vint(input: &[u8], max_len: u32) -> IResult<&[u8], ((u64, u64), bool)> {
    let (_, first) = be_u8(input)?;
    let len = first.leading_zeros() + 1;
    if len > max_len {
        return Err(malformed(input));
    }
    let (rest, bytes) = take(len as usize).parse(input)?;
    let raw = bytes
        .iter()
        .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
    let value_bits = 7 * len;
    let mask = (1u64 << value_bits) - 1;
    let value = raw & mask;
    Ok((rest, ((raw, value), value == mask)))
}

fn malformed(input: &[u8]) -> nom::Err<nom::error::Error<&[u8]>> {
    nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Verify))
}

/// The whole elements of known size directly inside `input`.
fn elements(input: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut rest = input;
    std::iter::from_fn(move || {
        let (after, element) = header(rest).ok()?;
        let len = usize::try_from(element.size?).ok()?;
        let payload = after.get(..len)?;
        rest = after.get(len..)?;
        Some((element.id, payload))
    })
}

fn uint(bytes: &[u8]) -> Option<u64> {
    (bytes.len() <= 8).then(|| {
        bytes
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte))
    })
}
