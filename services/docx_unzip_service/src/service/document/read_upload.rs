use std::borrow::Cow;
use std::io::Cursor;

use documents::domain::content::DocumentContentFailure;

use super::unzip;
use crate::models::DocumentBomPart;

/// The first bytes of an OLE compound file: a legacy Office file, or an
/// OpenXML package encrypted with a password.
const COMPOUND_FILE_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// The first bytes of a zip archive's first entry.
const ZIP_SIGNATURE: [u8; 4] = *b"PK\x03\x04";

/// The streams a password-encrypted OpenXML package keeps (MS-OFFCRYPTO).
const ENCRYPTION_STREAMS: [&str; 2] = ["/EncryptionInfo", "/EncryptedPackage"];

const CONTENT_TYPES_PART: &str = "[Content_Types].xml";

/// The content types of a Word package's main part. The part's name varies
/// (`word/document.xml`, `word/document2.xml`), its content type doesn't.
const WORD_MAIN_CONTENT_TYPES: [&str; 4] = [
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml",
    "application/vnd.ms-word.document.macroEnabled.main+xml",
    "application/vnd.ms-word.template.macroEnabledTemplate.main+xml",
];

/// What an uploaded `.docx` turned out to be.
#[derive(Debug)]
pub enum Upload {
    /// A Word document, read into its parts.
    Word(Vec<DocumentBomPart>),
    /// A file without Word parts that the PDF conversion may still read,
    /// since it opens files by their content: a legacy Office file, or a PDF,
    /// RTF, HTML or text file under a `.docx` name.
    WithoutParts,
    /// A file neither the unzip nor the PDF conversion can read.
    Unreadable(DocumentContentFailure),
}

/// Reads an uploaded `.docx` by its first bytes and, for a zip, its declared
/// parts.
pub fn read_upload(bytes: &[u8]) -> Upload {
    if bytes.starts_with(&COMPOUND_FILE_SIGNATURE) {
        return match cfb::CompoundFile::open(Cursor::new(bytes)) {
            Ok(file)
                if ENCRYPTION_STREAMS
                    .iter()
                    .all(|stream| file.is_stream(stream)) =>
            {
                Upload::Unreadable(DocumentContentFailure::PasswordProtected)
            }
            Ok(_) => Upload::WithoutParts,
            Err(_) => Upload::Unreadable(DocumentContentFailure::Damaged),
        };
    }
    if !bytes.starts_with(&ZIP_SIGNATURE) {
        return Upload::WithoutParts;
    }
    match unzip(bytes) {
        Ok(parts) if declares_word_main_part(&parts) => Upload::Word(parts),
        Ok(_) => Upload::WithoutParts,
        Err(_) => Upload::Unreadable(DocumentContentFailure::Damaged),
    }
}

fn declares_word_main_part(parts: &[DocumentBomPart]) -> bool {
    parts
        .iter()
        .find(|part| part.path == CONTENT_TYPES_PART)
        .and_then(|part| decode_xml(&part.content))
        .is_some_and(|content_types| {
            WORD_MAIN_CONTENT_TYPES
                .iter()
                .any(|content_type| content_types.contains(content_type))
        })
}

/// Decodes an XML part, which a package may store as UTF-8 or as UTF-16
/// marked by its byte order mark.
fn decode_xml(bytes: &[u8]) -> Option<Cow<'_, str>> {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => decode_utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => decode_utf16(rest, u16::from_be_bytes),
        _ => std::str::from_utf8(bytes).ok().map(Cow::Borrowed),
    }
}

fn decode_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<Cow<'static, str>> {
    let pairs = bytes.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return None;
    }
    let units: Vec<u16> = pairs.map(|pair| unit([pair[0], pair[1]])).collect();
    String::from_utf16(&units).ok().map(Cow::Owned)
}

#[cfg(test)]
mod test;
