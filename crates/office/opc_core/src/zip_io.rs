//! Pure-Rust, wasm-safe ZIP container reader and writer for OPC packages.
//!
//! Supports stored and DEFLATE entries, ZIP64 headers, data descriptors, and
//! raw compressed entry passthrough so untouched OPC parts are written back
//! byte-for-byte without recompression.

use std::borrow::Cow;

use crate::error::OpcError;

const LOCAL_HEADER_SIG: u32 = 0x0403_4b50;
const CENTRAL_HEADER_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const ZIP64_EOCD_SIG: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIG: u32 = 0x0706_4b50;
const ZIP64_EXTRA_ID: u16 = 0x0001;
const METHOD_STORED: u16 = 0;
const METHOD_DEFLATE: u16 = 8;
const FLAG_ENCRYPTED: u16 = 0x0001;
const FLAG_DATA_DESCRIPTOR: u16 = 0x0008;
const FLAG_UTF8: u16 = 0x0800;
const OLE_MAGIC: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];
const MAX_EOCD_SEARCH: usize = 0xFFFF + 22;
const DEFLATE_LEVEL: u8 = 6;
const DOS_EPOCH_DATE: u16 = (1 << 5) | 1;
const MIN_DEFLATE_BYTES: usize = 64;
const ZIP32_SENTINEL: u64 = 0xFFFF_FFFF;

/// Default maximum number of non-directory ZIP entries accepted when opening a package.
pub const DEFAULT_MAX_ENTRIES: usize = 65_535;
/// Default maximum uncompressed size of a single OPC part (256 MiB).
pub const DEFAULT_MAX_PART_SIZE: u64 = 256 * 1024 * 1024;
/// Default maximum total uncompressed size across all parts in a package (1 GiB).
pub const DEFAULT_MAX_TOTAL_SIZE: u64 = 1024 * 1024 * 1024;

/// Resource limits enforced when opening and inflating an [`crate::OpcPackage`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackageLimits {
    /// Maximum number of file entries permitted in the ZIP archive.
    pub max_entries: usize,
    /// Maximum uncompressed size of any single part in bytes.
    pub max_part_size: u64,
    /// Maximum cumulative uncompressed size of all parts in bytes.
    pub max_total_size: u64,
}

impl Default for PackageLimits {
    fn default() -> Self {
        Self {
            max_entries: DEFAULT_MAX_ENTRIES,
            max_part_size: DEFAULT_MAX_PART_SIZE,
            max_total_size: DEFAULT_MAX_TOTAL_SIZE,
        }
    }
}

/// One entry in a parsed ZIP archive referencing its original compressed byte range.
#[derive(Clone, Debug)]
pub(crate) struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub mod_time: u16,
    pub mod_date: u16,
    pub data_start: usize,
}

/// Parsed ZIP central directory referencing an in-memory archive buffer.
pub(crate) struct ZipArchive<'a> {
    #[cfg(test)]
    bytes: &'a [u8],
    #[cfg(not(test))]
    _marker: std::marker::PhantomData<&'a [u8]>,
    entries: Vec<ZipEntry>,
}

fn checked_offset(base: usize, delta: usize) -> Result<usize, OpcError> {
    base.checked_add(delta)
        .ok_or_else(|| OpcError::Zip("archive offset overflow".into()))
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16, OpcError> {
    let end = checked_offset(at, 2)?;
    bytes
        .get(at..end)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| OpcError::Zip("truncated archive".into()))
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32, OpcError> {
    let end = checked_offset(at, 4)?;
    bytes
        .get(at..end)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| OpcError::Zip("truncated archive".into()))
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64, OpcError> {
    let end = checked_offset(at, 8)?;
    bytes
        .get(at..end)
        .map(|s| u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
        .ok_or_else(|| OpcError::Zip("truncated archive".into()))
}

fn to_usize(value: u64) -> Result<usize, OpcError> {
    usize::try_from(value).map_err(|_| OpcError::Zip("offset exceeds address space".into()))
}

fn decode_cp437(raw: &[u8]) -> String {
    const HIGH: [char; 128] = [
        'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ',
        'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú',
        'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡',
        '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟',
        '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘',
        '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ',
        '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²',
        '■', '\u{a0}',
    ];
    raw.iter()
        .map(|&b| {
            if b < 0x80 {
                b as char
            } else {
                HIGH[(b - 0x80) as usize]
            }
        })
        .collect()
}

fn decode_name(raw: &[u8], flags: u16) -> String {
    if flags & FLAG_UTF8 != 0 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_owned(),
        Err(_) => decode_cp437(raw),
    }
}

impl<'a> ZipArchive<'a> {
    pub(crate) fn parse(bytes: &'a [u8], limits: PackageLimits) -> Result<Self, OpcError> {
        if bytes.starts_with(&OLE_MAGIC) {
            return Err(OpcError::Unsupported(
                "OLE compound document (legacy binary Office file or encrypted package)".into(),
            ));
        }

        let eocd = find_eocd(bytes)?;
        let mut entry_count = u64::from(u16_at(bytes, checked_offset(eocd, 10)?)?);
        let mut cd_size = u64::from(u32_at(bytes, checked_offset(eocd, 12)?)?);
        let mut cd_offset = u64::from(u32_at(bytes, checked_offset(eocd, 16)?)?);

        if (entry_count == 0xFFFF || cd_size == ZIP32_SENTINEL || cd_offset == ZIP32_SENTINEL)
            && eocd >= 20
            && u32_at(bytes, eocd - 20)? == ZIP64_LOCATOR_SIG
        {
            let z64 = to_usize(u64_at(bytes, checked_offset(eocd - 20, 8)?)?)?;
            if u32_at(bytes, z64)? != ZIP64_EOCD_SIG {
                return Err(OpcError::Zip("bad ZIP64 end of central directory".into()));
            }
            entry_count = u64_at(bytes, checked_offset(z64, 32)?)?;
            cd_size = u64_at(bytes, checked_offset(z64, 40)?)?;
            cd_offset = u64_at(bytes, checked_offset(z64, 48)?)?;
        }

        let cd_start = to_usize(cd_offset)?;
        let cd_end = cd_start
            .checked_add(to_usize(cd_size)?)
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| OpcError::Zip("central directory out of bounds".into()))?;

        // Each central directory header is at least 46 bytes; reject inconsistent counts early.
        if entry_count > ((cd_end - cd_start) as u64) / 46 {
            return Err(OpcError::Zip(
                "central directory entry count is inconsistent".into(),
            ));
        }

        let mut entries = Vec::with_capacity(
            usize::try_from(entry_count)
                .unwrap_or(0)
                .min(limits.max_entries),
        );
        let mut at = cd_start;
        let mut parsed_records: u64 = 0;
        let mut total_uncompressed: u64 = 0;

        while parsed_records < entry_count && at.checked_add(46).is_some_and(|end| end <= cd_end) {
            parsed_records += 1;
            if u32_at(bytes, at)? != CENTRAL_HEADER_SIG {
                return Err(OpcError::Zip("bad central directory header".into()));
            }
            let flags = u16_at(bytes, checked_offset(at, 8)?)?;
            let method = u16_at(bytes, checked_offset(at, 10)?)?;
            let mod_time = u16_at(bytes, checked_offset(at, 12)?)?;
            let mod_date = u16_at(bytes, checked_offset(at, 14)?)?;
            let crc32 = u32_at(bytes, checked_offset(at, 16)?)?;
            let mut compressed_size = u64::from(u32_at(bytes, checked_offset(at, 20)?)?);
            let mut uncompressed_size = u64::from(u32_at(bytes, checked_offset(at, 24)?)?);
            let name_len = usize::from(u16_at(bytes, checked_offset(at, 28)?)?);
            let extra_len = usize::from(u16_at(bytes, checked_offset(at, 30)?)?);
            let comment_len = usize::from(u16_at(bytes, checked_offset(at, 32)?)?);
            let mut local_offset = u64::from(u32_at(bytes, checked_offset(at, 42)?)?);

            let name_start = checked_offset(at, 46)?;
            let name_end = checked_offset(name_start, name_len)?;
            let extra_end = checked_offset(name_end, extra_len)?;
            let next_at = checked_offset(extra_end, comment_len)?;
            if next_at > cd_end {
                return Err(OpcError::Zip(
                    "central directory record out of bounds".into(),
                ));
            }

            let name_raw = bytes
                .get(name_start..name_end)
                .ok_or_else(|| OpcError::Zip("truncated entry name".into()))?;
            let extra = bytes
                .get(name_end..extra_end)
                .ok_or_else(|| OpcError::Zip("truncated extra field".into()))?;
            apply_zip64_extra(
                extra,
                &mut uncompressed_size,
                &mut compressed_size,
                &mut local_offset,
            )?;

            at = next_at;

            let name = decode_name(name_raw, flags);
            if name.ends_with('/') {
                continue;
            }
            if entries.len() >= limits.max_entries {
                return Err(OpcError::LimitExceeded(format!(
                    "archive entry count exceeds limit of {}",
                    limits.max_entries
                )));
            }
            if flags & FLAG_ENCRYPTED != 0 {
                return Err(OpcError::Unsupported(format!("encrypted zip entry {name}")));
            }
            if method == METHOD_STORED && compressed_size != uncompressed_size {
                return Err(OpcError::Zip(format!(
                    "stored entry {name} compressed size ({compressed_size}) != uncompressed size ({uncompressed_size})"
                )));
            }
            if uncompressed_size > limits.max_part_size {
                return Err(OpcError::LimitExceeded(format!(
                    "zip entry {name} declared size {uncompressed_size} exceeds limit {}",
                    limits.max_part_size
                )));
            }
            total_uncompressed = total_uncompressed.saturating_add(uncompressed_size);
            if total_uncompressed > limits.max_total_size {
                return Err(OpcError::LimitExceeded(format!(
                    "archive declared total uncompressed size exceeds limit {}",
                    limits.max_total_size
                )));
            }

            let lo = to_usize(local_offset)?;
            if u32_at(bytes, lo)? != LOCAL_HEADER_SIG {
                return Err(OpcError::Zip("bad local file header".into()));
            }
            let local_flags = u16_at(bytes, checked_offset(lo, 6)?)?;
            let local_method = u16_at(bytes, checked_offset(lo, 8)?)?;
            let local_crc32 = u32_at(bytes, checked_offset(lo, 14)?)?;
            let local_comp = u32_at(bytes, checked_offset(lo, 18)?)?;
            let local_uncomp = u32_at(bytes, checked_offset(lo, 22)?)?;
            let local_name_len = usize::from(u16_at(bytes, checked_offset(lo, 26)?)?);
            let local_extra_len = usize::from(u16_at(bytes, checked_offset(lo, 28)?)?);

            if local_flags & FLAG_ENCRYPTED != 0 {
                return Err(OpcError::Unsupported(format!(
                    "encrypted local zip entry {name}"
                )));
            }
            if local_method != method {
                return Err(OpcError::Zip(format!(
                    "local header compression method mismatch for {name}"
                )));
            }

            let local_name_start = checked_offset(lo, 30)?;
            let local_name_end = checked_offset(local_name_start, local_name_len)?;
            let data_start = checked_offset(local_name_end, local_extra_len)?;
            let local_name_raw = bytes
                .get(local_name_start..local_name_end)
                .ok_or_else(|| OpcError::Zip("truncated local entry name".into()))?;
            let local_name = decode_name(local_name_raw, local_flags);
            if local_name != name {
                return Err(OpcError::Zip(format!(
                    "local header filename mismatch (cd `{name}`, local `{local_name}`)"
                )));
            }

            // When bit 3 (data descriptor) is clear, cross-check non-ZIP64 local CRC and sizes
            // against the central directory to prevent parser differentials.
            if local_flags & FLAG_DATA_DESCRIPTOR == 0 {
                if local_crc32 != crc32 {
                    return Err(OpcError::Zip(format!(
                        "local header CRC-32 mismatch for {name}"
                    )));
                }
                if local_comp != ZIP32_SENTINEL as u32 && u64::from(local_comp) != compressed_size {
                    return Err(OpcError::Zip(format!(
                        "local header compressed size mismatch for {name}"
                    )));
                }
                if local_uncomp != ZIP32_SENTINEL as u32
                    && u64::from(local_uncomp) != uncompressed_size
                {
                    return Err(OpcError::Zip(format!(
                        "local header uncompressed size mismatch for {name}"
                    )));
                }
            }

            let data_end = checked_offset(data_start, to_usize(compressed_size)?)?;
            if data_end > bytes.len() {
                return Err(OpcError::Zip("entry data out of bounds".into()));
            }

            entries.push(ZipEntry {
                name,
                method,
                crc32,
                compressed_size,
                uncompressed_size,
                mod_time,
                mod_date,
                data_start,
            });
        }

        Ok(Self {
            #[cfg(test)]
            bytes,
            #[cfg(not(test))]
            _marker: std::marker::PhantomData,
            entries,
        })
    }

    pub(crate) fn entries(&self) -> &[ZipEntry] {
        &self.entries
    }

    #[cfg(test)]
    pub(crate) fn raw_data(&self, entry: &ZipEntry) -> &'a [u8] {
        &self.bytes[entry.data_start..entry.data_start + entry.compressed_size as usize]
    }
}

/// Inflates an archive entry with strict ZIP-bomb size and CRC-32 verification.
pub(crate) fn inflate_entry(
    entry: &ZipEntry,
    raw: &[u8],
    limits: PackageLimits,
) -> Result<Vec<u8>, OpcError> {
    let max_bytes = entry.uncompressed_size.min(limits.max_part_size);
    let max_usize = usize::try_from(max_bytes)
        .map_err(|_| OpcError::LimitExceeded("part size exceeds address space".into()))?;

    let data = match entry.method {
        METHOD_STORED => {
            if entry.compressed_size != entry.uncompressed_size {
                return Err(OpcError::Zip(format!(
                    "stored entry {} compressed size ({}) != uncompressed size ({})",
                    entry.name, entry.compressed_size, entry.uncompressed_size
                )));
            }
            if (raw.len() as u64) > limits.max_part_size {
                return Err(OpcError::LimitExceeded(format!(
                    "stored entry {} exceeds part size limit",
                    entry.name
                )));
            }
            if (raw.len() as u64) != entry.uncompressed_size {
                return Err(OpcError::Zip(format!(
                    "stored entry {} raw length ({}) != declared uncompressed size ({})",
                    entry.name,
                    raw.len(),
                    entry.uncompressed_size
                )));
            }
            raw.to_vec()
        }
        METHOD_DEFLATE => {
            // `decompress_to_vec_with_limit` bounds output during inflation, catching spoofed
            // `uncompressed_size` headers that understate the true DEFLATE expansion.
            miniz_oxide::inflate::decompress_to_vec_with_limit(raw, max_usize).map_err(|err| {
                if err.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
                    OpcError::LimitExceeded(format!(
                        "deflated entry {} expands beyond allowed size {}",
                        entry.name, max_bytes
                    ))
                } else {
                    OpcError::Zip(format!("corrupt deflate stream in {}", entry.name))
                }
            })?
        }
        other => {
            return Err(OpcError::Unsupported(format!(
                "zip compression method {other} in {}",
                entry.name
            )));
        }
    };

    if data.len() as u64 != entry.uncompressed_size {
        return Err(OpcError::Zip(format!(
            "entry {} uncompressed size mismatch (declared {}, actual {})",
            entry.name,
            entry.uncompressed_size,
            data.len()
        )));
    }
    if crc32(&data) != entry.crc32 {
        return Err(OpcError::Zip(format!(
            "entry {} CRC-32 checksum mismatch",
            entry.name
        )));
    }
    Ok(data)
}

fn apply_zip64_extra(
    mut extra: &[u8],
    uncompressed: &mut u64,
    compressed: &mut u64,
    offset: &mut u64,
) -> Result<(), OpcError> {
    while extra.len() >= 4 {
        let id = u16::from_le_bytes([extra[0], extra[1]]);
        let len = usize::from(u16::from_le_bytes([extra[2], extra[3]]));
        let end = checked_offset(4, len)?;
        let body = extra
            .get(4..end)
            .ok_or_else(|| OpcError::Zip("truncated extra field".into()))?;
        if id == ZIP64_EXTRA_ID {
            let mut at = 0;
            for field in [&mut *uncompressed, &mut *compressed, &mut *offset] {
                if *field == ZIP32_SENTINEL {
                    *field = u64_at(body, at)?;
                    at = checked_offset(at, 8)?;
                }
            }
        }
        extra = &extra[end..];
    }
    Ok(())
}

fn find_eocd(bytes: &[u8]) -> Result<usize, OpcError> {
    if bytes.len() < 22 {
        return Err(OpcError::Zip(
            "file is too small to be a zip archive".into(),
        ));
    }
    let lowest = bytes.len().saturating_sub(MAX_EOCD_SEARCH);
    let mut at = bytes.len() - 22;
    loop {
        if u32_at(bytes, at)? == EOCD_SIG {
            let comment_len = usize::from(u16_at(bytes, checked_offset(at, 20)?)?);
            if checked_offset(at, 22)
                .and_then(|v| checked_offset(v, comment_len))
                .is_ok_and(|end| end == bytes.len())
            {
                return Ok(at);
            }
        }
        if at == lowest {
            return Err(OpcError::Zip(
                "not a zip archive (no end of central directory)".into(),
            ));
        }
        at -= 1;
    }
}

/// Payload for an entry written to a [`ZipWriter`].
pub(crate) enum WriteData<'a> {
    /// Fresh uncompressed bytes to deflate (or store when `compress` is false).
    Fresh { data: &'a [u8], compress: bool },
    /// Original compressed bytes copied verbatim from the source archive.
    Raw { entry: &'a ZipEntry, raw: &'a [u8] },
}

struct WrittenEntry {
    name: String,
    method: u16,
    crc32: u32,
    compressed: u64,
    uncompressed: u64,
    mod_time: u16,
    mod_date: u16,
    offset: u64,
}

/// Streaming in-memory ZIP writer supporting verbatim raw-entry passthrough.
#[derive(Default)]
pub(crate) struct ZipWriter {
    out: Vec<u8>,
    written: Vec<WrittenEntry>,
}

impl ZipWriter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn add(&mut self, name: &str, data: WriteData<'_>) -> Result<(), OpcError> {
        let (method, crc, uncompressed, mod_time, mod_date, payload): (
            u16,
            u32,
            u64,
            u16,
            u16,
            Cow<'_, [u8]>,
        ) = match data {
            WriteData::Fresh { data, compress } => {
                let crc = crc32(data);
                if compress && data.len() > MIN_DEFLATE_BYTES {
                    let deflated = miniz_oxide::deflate::compress_to_vec(data, DEFLATE_LEVEL);
                    (
                        METHOD_DEFLATE,
                        crc,
                        data.len() as u64,
                        0,
                        DOS_EPOCH_DATE,
                        Cow::Owned(deflated),
                    )
                } else {
                    (
                        METHOD_STORED,
                        crc,
                        data.len() as u64,
                        0,
                        DOS_EPOCH_DATE,
                        Cow::Borrowed(data),
                    )
                }
            }
            WriteData::Raw { entry, raw } => (
                entry.method,
                entry.crc32,
                entry.uncompressed_size,
                entry.mod_time,
                entry.mod_date,
                Cow::Borrowed(raw),
            ),
        };

        let offset = self.out.len() as u64;
        let compressed = payload.len() as u64;
        if offset >= ZIP32_SENTINEL
            || compressed >= ZIP32_SENTINEL
            || uncompressed >= ZIP32_SENTINEL
        {
            return Err(OpcError::LimitExceeded(
                "package exceeds ZIP32 4 GiB boundary".into(),
            ));
        }
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| OpcError::Zip("entry name too long".into()))?;
        let flags = if name.is_ascii() { 0 } else { FLAG_UTF8 };

        let out = &mut self.out;
        out.extend_from_slice(&LOCAL_HEADER_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&mod_time.to_le_bytes());
        out.extend_from_slice(&mod_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(compressed as u32).to_le_bytes());
        out.extend_from_slice(&(uncompressed as u32).to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);

        self.written.push(WrittenEntry {
            name: name.to_owned(),
            method,
            crc32: crc,
            compressed,
            uncompressed,
            mod_time,
            mod_date,
            offset,
        });
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<Vec<u8>, OpcError> {
        let cd_start = self.out.len() as u64;
        if self.written.len() >= usize::from(u16::MAX) {
            return Err(OpcError::LimitExceeded(
                "too many package parts for ZIP32 central directory".into(),
            ));
        }
        let count = self.written.len() as u16;
        for w in &self.written {
            let flags: u16 = if w.name.is_ascii() { 0 } else { FLAG_UTF8 };
            let out = &mut self.out;
            out.extend_from_slice(&CENTRAL_HEADER_SIG.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&w.method.to_le_bytes());
            out.extend_from_slice(&w.mod_time.to_le_bytes());
            out.extend_from_slice(&w.mod_date.to_le_bytes());
            out.extend_from_slice(&w.crc32.to_le_bytes());
            out.extend_from_slice(&(w.compressed as u32).to_le_bytes());
            out.extend_from_slice(&(w.uncompressed as u32).to_le_bytes());
            out.extend_from_slice(&(w.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(w.offset as u32).to_le_bytes());
            out.extend_from_slice(w.name.as_bytes());
        }
        let cd_size = self.out.len() as u64 - cd_start;
        if cd_start >= ZIP32_SENTINEL || cd_size >= ZIP32_SENTINEL {
            return Err(OpcError::LimitExceeded(
                "package exceeds ZIP32 4 GiB boundary".into(),
            ));
        }
        let out = &mut self.out;
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&(cd_size as u32).to_le_bytes());
        out.extend_from_slice(&(cd_start as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        Ok(self.out)
    }
}

/// Computes IEEE 802.3 CRC-32 as used by ZIP archives.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    crc32fast::hash(data)
}

#[cfg(test)]
mod test;
