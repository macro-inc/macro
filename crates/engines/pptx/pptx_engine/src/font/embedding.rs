//! Font files embedded in documents: unwrapping them to plain OpenType and
//! reading what their licenses allow.
//!
//! A presentation's `p:embeddedFontLst` points at `.fntdata` parts, which
//! come in three shapes:
//! - Embedded OpenType (EOT), which PowerPoint writes: a header, then the
//!   font, optionally XOR-encrypted with `0x50` and MicroType Express
//!   compressed (<https://www.w3.org/submissions/EOT/>; decompressed by
//!   `font_db::mtx`).
//! - A plain TrueType or OpenType file, which Google Slides and most
//!   generators write.
//! - The ECMA-376 obfuscation Word uses for `.odttf`: the first 32 bytes
//!   XOR'd with the GUID that names the part.

use skrifa::raw::types::Tag;
use skrifa::raw::{FontRef, TableProvider};

/// What a font's license lets a document reader do with it (OS/2 `fsType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Embedding {
    /// May be installed: no restriction.
    Installable,
    /// May be used to view and edit the document.
    Editable,
    /// May be used to view and print the document. The specification asks
    /// for such documents to open read-only; the engine still draws the font
    /// while the document is edited, so its text keeps its look.
    PreviewPrint,
    /// May not be used: the font's license forbids embedding, or it allows
    /// only bitmaps, which the engine does not draw.
    Restricted,
}

/// Why an embedded font file could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnwrapError {
    /// Not a font in any of the known shapes, or a damaged one.
    Unrecognized,
}

const EOT_MAGIC: u16 = 0x504C;
const EOT_MAGIC_OFFSET: usize = 34;
const EOT_VERSIONS: [u32; 3] = [0x0001_0000, 0x0002_0001, 0x0002_0002];
const EOT_COMPRESSED: u32 = 0x0000_0004;
const EOT_XOR_ENCRYPTED: u32 = 0x1000_0000;
const EOT_XOR_KEY: u8 = 0x50;
/// The fixed part of an EOT header, up to the family name's size.
const EOT_FIXED_HEADER: usize = 82;

/// OS/2 `fsType` bits.
const RESTRICTED: u16 = 0x0002;
const PREVIEW_PRINT: u16 = 0x0004;
const EDITABLE: u16 = 0x0008;
const BITMAP_ONLY: u16 = 0x0200;

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// Whether `bytes` start like a TrueType, OpenType, or collection file.
fn is_sfnt(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf")
    )
}

/// The font inside an EOT file, or `None` when `bytes` is not one.
fn unwrap_eot(bytes: &[u8]) -> Option<Result<Vec<u8>, UnwrapError>> {
    if bytes.len() < EOT_FIXED_HEADER
        || u16_le(bytes, EOT_MAGIC_OFFSET)? != EOT_MAGIC
        || !EOT_VERSIONS.contains(&u32_le(bytes, 8)?)
    {
        return None;
    }
    let eot_size = usize::try_from(u32_le(bytes, 0)?).ok()?;
    let data_size = usize::try_from(u32_le(bytes, 4)?).ok()?;
    let flags = u32_le(bytes, 12)?;
    // The font data ends the structure in every version.
    let end = eot_size.min(bytes.len());
    let start = end.checked_sub(data_size)?;
    if start < EOT_FIXED_HEADER {
        return Some(Err(UnwrapError::Unrecognized));
    }
    let mut data = bytes.get(start..end)?.to_vec();
    if flags & EOT_XOR_ENCRYPTED != 0 {
        for b in &mut data {
            *b ^= EOT_XOR_KEY;
        }
    }
    // Compressed after the XOR is undone.
    if flags & EOT_COMPRESSED != 0 {
        let Some(sfnt) = font_db::mtx::decompress(&data) else {
            return Some(Err(UnwrapError::Unrecognized));
        };
        data = sfnt;
    }
    Some(if is_sfnt(&data) {
        Ok(data)
    } else {
        Err(UnwrapError::Unrecognized)
    })
}

/// The 16 bytes of a GUID (`{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`, braces
/// and dashes optional), in the order its hex digits are written.
fn guid_bytes(guid: &str) -> Option<[u8; 16]> {
    let hex: String = guid
        .chars()
        .filter(|c| !matches!(c, '{' | '}' | '-'))
        .collect();
    if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0u8; 16];
    for (i, k) in key.iter_mut().enumerate() {
        *k = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(key)
}

/// The obfuscation key of a GUID-named part (`/ppt/fonts/{GUID}.fntdata`):
/// its file name without the extension.
pub fn part_name_key(part_name: &str) -> &str {
    let file = part_name.rsplit('/').next().unwrap_or(part_name);
    file.split('.').next().unwrap_or(file)
}

/// Undoes ECMA-376 font obfuscation: each of the first 32 bytes was XOR'd
/// with the GUID's bytes, last first.
fn deobfuscate(bytes: &[u8], key: &[u8; 16]) -> Vec<u8> {
    let mut data = bytes.to_vec();
    for (i, b) in data.iter_mut().take(32).enumerate() {
        *b ^= key[15 - i % 16];
    }
    data
}

/// The plain OpenType bytes of an embedded font file. `obfuscation_key` is
/// the GUID ECMA-376 obfuscation would use: Word's `w:fontKey`, or for a
/// presentation the part's file name ([`part_name_key`]).
pub fn unwrap(bytes: &[u8], obfuscation_key: Option<&str>) -> Result<Vec<u8>, UnwrapError> {
    if let Some(result) = unwrap_eot(bytes) {
        return result;
    }
    // A plain font passes through only when it parses: obfuscation can
    // leave the first four bytes looking like a font's.
    if is_sfnt(bytes) && crate::font::has_usable_face(bytes) {
        return Ok(bytes.to_vec());
    }
    if let Some(key) = obfuscation_key.and_then(guid_bytes) {
        let data = deobfuscate(bytes, &key);
        if is_sfnt(&data) && crate::font::has_usable_face(&data) {
            return Ok(data);
        }
    }
    if is_sfnt(bytes) {
        // Damaged: the caller reports it unreadable.
        return Ok(bytes.to_vec());
    }
    Err(UnwrapError::Unrecognized)
}

/// What the license of the font in `sfnt` allows, by its OS/2 `fsType`
/// (the least restrictive of the bits set, as the OpenType specification
/// says). A font without an OS/2 table is installable; one whose OS/2 table
/// or file cannot be read is restricted, so an unreadable permission never
/// reads as a free one. For a collection, its first face decides.
pub fn embedding(sfnt: &[u8]) -> Embedding {
    let font = match FontRef::from_index(sfnt, 0) {
        Ok(font) if crate::font::has_usable_face(sfnt) => font,
        _ => return Embedding::Restricted,
    };
    let os2_tag = Tag::new(b"OS/2");
    let has_os2 = font
        .table_directory
        .table_records()
        .iter()
        .any(|record| record.tag() == os2_tag);
    let (version, fs_type) = if has_os2 {
        match font.os2() {
            Ok(os2) => (os2.version(), os2.fs_type()),
            Err(_) => return Embedding::Restricted,
        }
    } else {
        (0, 0)
    };
    // Versions 0 and 1 define only bits 0-3; later bits must be ignored.
    if version >= 2 && fs_type & BITMAP_ONLY != 0 {
        Embedding::Restricted
    } else if fs_type & 0x000F == 0 {
        Embedding::Installable
    } else if fs_type & EDITABLE != 0 {
        Embedding::Editable
    } else if fs_type & PREVIEW_PRINT != 0 {
        Embedding::PreviewPrint
    } else if fs_type & RESTRICTED != 0 {
        Embedding::Restricted
    } else {
        // Only the reserved bit 0 is set.
        Embedding::Installable
    }
}

#[cfg(test)]
mod test;
