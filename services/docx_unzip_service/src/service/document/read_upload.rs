use std::borrow::Cow;
use std::io::{Cursor, Read, Seek};

use documents::domain::content::DocumentContentFailure;

use super::unzip;
use crate::models::{DocumentBomPart, StagedObject};

/// The first bytes of an OLE compound file: a legacy Office file, or an
/// OpenXML package encrypted with a password.
const COMPOUND_FILE_SIGNATURE: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// The first bytes of a zip archive's first entry.
const ZIP_SIGNATURE: [u8; 4] = *b"PK\x03\x04";

/// The streams a password-encrypted OpenXML package keeps (MS-OFFCRYPTO).
const ENCRYPTION_STREAMS: [&str; 2] = ["/EncryptionInfo", "/EncryptedPackage"];

/// The stream of a legacy Word file (`.doc`) that starts with its File
/// Information Block (MS-DOC).
const WORD_DOCUMENT_STREAM: &str = "/WordDocument";

/// `wIdent`, the first two bytes of a Word File Information Block: Word 97
/// and later, and Word 6 and 95, whose flags sit in the same place.
const WORD_FIB_IDENTS: [u16; 2] = [0xA5EC, 0xA5DC];

/// `fEncrypted` in the flags at bytes 10 and 11 of the File Information
/// Block: the file is protected with a password.
const WORD_FIB_ENCRYPTED: u16 = 0x0100;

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
    /// A legacy Word file (`.doc`) under a `.docx` name, which the `.doc`
    /// upgrade's conversion turns into a Word document.
    LegacyWord,
    /// A file without Word parts that the PDF conversion may still read,
    /// since it opens files by their content: a legacy Excel or PowerPoint
    /// file, or a PDF, RTF, HTML or text file under a `.docx` name.
    WithoutParts,
    /// A file neither the unzip nor the PDF conversion can read.
    Unreadable(DocumentContentFailure),
}

impl Upload {
    /// What the upload turned out to be, for its span.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Word(_) => "word",
            Self::LegacyWord => "legacy_word",
            Self::WithoutParts => "without_parts",
            Self::Unreadable(_) => "unreadable",
        }
    }
}

/// What the unzip step does with a staged object.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Save its Word parts and convert it to PDF.
    Unzip(Vec<DocumentBomPart>),
    /// Keep the original and ask for the `.doc` upgrade.
    Upgrade,
    /// Keep the original and convert it to PDF as it is.
    KeepOriginal,
    /// Keep the original and mark the document failed.
    Fail(DocumentContentFailure),
    /// The upgrade wrote something that isn't a Word document: mark the
    /// document damaged. Its upload already kept the original.
    UpgradeFailed,
}

impl Route {
    /// Whether the route keeps the staged object as the document's original.
    /// The upgrade's output never does: the original is what was uploaded.
    pub fn keeps_original(&self) -> bool {
        match self {
            Self::Upgrade | Self::KeepOriginal | Self::Fail(_) => true,
            Self::Unzip(_) | Self::UpgradeFailed => false,
        }
    }

    /// The route's name, for its span.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Unzip(_) => "unzip",
            Self::Upgrade => "upgrade",
            Self::KeepOriginal => "keep_original",
            Self::Fail(_) => "fail",
            Self::UpgradeFailed => "upgrade_failed",
        }
    }
}

/// Decides what happens to a staged object. The `.doc` upgrade's own output
/// is unzipped only when it is a Word document: anything else fails, so an
/// upgrade can never ask for another upgrade of its own output.
pub fn route(object: &StagedObject, upload: Upload) -> Route {
    match (object, upload) {
        (_, Upload::Word(parts)) => Route::Unzip(parts),
        (StagedObject::Upgraded { .. }, _) => Route::UpgradeFailed,
        (StagedObject::Upload, Upload::LegacyWord) => Route::Upgrade,
        (StagedObject::Upload, Upload::WithoutParts) => Route::KeepOriginal,
        (StagedObject::Upload, Upload::Unreadable(failure)) => Route::Fail(failure),
    }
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
            Ok(mut file) if file.is_stream(WORD_DOCUMENT_STREAM) => read_legacy_word(&mut file),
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

/// A legacy Word file is protected with a password when its File
/// Information Block says so; such a file keeps no encryption streams.
/// Anything else is left to the upgrade's conversion to read.
fn read_legacy_word<F: Read + Seek>(file: &mut cfb::CompoundFile<F>) -> Upload {
    let mut fib_base = [0; 12];
    let encrypted = file
        .open_stream(WORD_DOCUMENT_STREAM)
        .and_then(|mut stream| stream.read_exact(&mut fib_base))
        .is_ok_and(|()| {
            WORD_FIB_IDENTS.contains(&u16::from_le_bytes([fib_base[0], fib_base[1]]))
                && u16::from_le_bytes([fib_base[10], fib_base[11]]) & WORD_FIB_ENCRYPTED != 0
        });
    if encrypted {
        Upload::Unreadable(DocumentContentFailure::PasswordProtected)
    } else {
        Upload::LegacyWord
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
