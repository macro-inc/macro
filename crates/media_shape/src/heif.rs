//! HEIF and AVIF still images (an iPhone's HEIC photos): the primary
//! image's size, from the `meta` box an encoder writes before the pixels.

use super::PixelSize;
use super::mp4::children;
use nom::IResult;
use nom::Parser as _;
use nom::bytes::complete::take;
use nom::number::complete::{be_u8, be_u16, be_u24, be_u32};

#[cfg(test)]
mod test;

/// The primary image's size as displayed (its rotation applied), or `None`
/// when `bytes` isn't a HEIF file or its `meta` box isn't in them.
pub(crate) fn heif_size(bytes: &[u8]) -> Option<PixelSize> {
    let brand = children(bytes, b"ftyp").next()?.get(..4)?;
    if !HEIF_BRANDS.contains(&brand) {
        return None;
    }
    // `meta` is a full box: version and flags before its children.
    let meta = children(bytes, b"meta").next()?.get(4..)?;
    let primary = children(meta, b"pitm")
        .next()
        .and_then(|pitm| pitm_item(pitm).ok())
        .map(|(_, item)| item)?;
    let iprp = children(meta, b"iprp").next()?;
    let properties: Vec<([u8; 4], &[u8])> = children_of_any(children(iprp, b"ipco").next()?);
    let indexes = children(iprp, b"ipma")
        .filter_map(|ipma| ipma_entries(ipma).ok().map(|(_, entries)| entries))
        .flatten()
        .find(|(item, _)| *item == primary)
        .map(|(_, indexes)| indexes)?;
    let property = |kind: &[u8; 4]| {
        indexes
            .iter()
            .filter_map(|index| properties.get(usize::from(*index).checked_sub(1)?))
            .find(|(found, _)| found == kind)
            .map(|(_, payload)| *payload)
    };
    let size =
        property(b"ispe").and_then(|ispe| ispe_size(ispe).ok().and_then(|(_, size)| size))?;
    let quarter_turns = property(b"irot")
        .and_then(|irot| irot.first())
        .map_or(0, |angle| angle & 0b11);
    Some(if quarter_turns % 2 == 1 {
        size.turned()
    } else {
        size
    })
}

const HEIF_BRANDS: [&[u8]; 8] = [
    b"heic", b"heix", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis",
];

/// Every whole box directly inside `input`, with its type.
fn children_of_any(input: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut rest = input;
    std::iter::from_fn(|| {
        let header = super::mp4::box_header(rest)?;
        let len = match header.extent {
            super::mp4::BoxExtent::Bytes(len) => usize::try_from(len).ok()?,
            super::mp4::BoxExtent::ToEnd => rest.len(),
        };
        let payload = rest.get(usize::from(header.header_len)..len)?;
        rest = rest.get(len..)?;
        Some((header.kind, payload))
    })
    .collect()
}

/// Primary item: the item id the file shows.
fn pitm_item(input: &[u8]) -> IResult<&[u8], u32> {
    let (input, version) = be_u8(input)?;
    let (input, _flags) = be_u24(input)?;
    if version == 0 {
        let (input, item) = be_u16(input)?;
        Ok((input, u32::from(item)))
    } else {
        be_u32(input)
    }
}

/// Item property associations: each item id with its 1-based property
/// indexes into `ipco`.
fn ipma_entries(input: &[u8]) -> IResult<&[u8], Vec<(u32, Vec<u16>)>> {
    let (input, version) = be_u8(input)?;
    let (input, flags) = be_u24(input)?;
    let (mut input, count) = be_u32(input)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let (rest, item) = if version < 1 {
            be_u16(input).map(|(rest, item)| (rest, u32::from(item)))?
        } else {
            be_u32(input)?
        };
        let (mut rest, associations) = be_u8(rest)?;
        let mut indexes = Vec::with_capacity(usize::from(associations));
        for _ in 0..associations {
            // The top bit marks an essential property; the rest is the index.
            let (next, index) = if flags & 1 == 1 {
                be_u16(rest).map(|(next, index)| (next, index & 0x7fff))?
            } else {
                be_u8(rest).map(|(next, index)| (next, u16::from(index & 0x7f)))?
            };
            indexes.push(index);
            rest = next;
        }
        entries.push((item, indexes));
        input = rest;
    }
    Ok((input, entries))
}

/// Image spatial extents: width and height in pixels.
fn ispe_size(input: &[u8]) -> IResult<&[u8], Option<PixelSize>> {
    let (input, _version_and_flags) = take(4usize).parse(input)?;
    let (input, width) = be_u32(input)?;
    let (input, height) = be_u32(input)?;
    Ok((input, PixelSize::new(width, height)))
}
