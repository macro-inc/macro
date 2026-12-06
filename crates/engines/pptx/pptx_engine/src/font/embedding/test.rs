use super::*;

const CALADEA: &[u8] = include_bytes!("../../../fonts/Caladea-Regular.ttf");
const HEBREW: &[u8] = include_bytes!("../../../fonts/NotoSansHebrew-Regular.ttf");
/// `HEBREW` compressed by sfntly's MicroType Express encoder.
const HEBREW_MTX: &[u8] =
    include_bytes!("../../../../../font_db/src/mtx/testdata/NotoSansHebrew-Regular.mtx");
const GUID: &str = "{0F1E2D3C-4B5A-6978-8796-A5B4C3D2E1F0}";

/// `sfnt` with its OS/2 `fsType` set to `fs_type`.
fn with_fs_type(sfnt: &[u8], fs_type: u16) -> Vec<u8> {
    let mut data = sfnt.to_vec();
    let tables = usize::from(u16::from_be_bytes([data[4], data[5]]));
    let os2 = (0..tables)
        .map(|i| 12 + i * 16)
        .find(|&record| &data[record..record + 4] == b"OS/2")
        .map(|record| u32::from_be_bytes(data[record + 8..record + 12].try_into().unwrap()))
        .unwrap() as usize;
    data[os2 + 8..os2 + 10].copy_from_slice(&fs_type.to_be_bytes());
    data
}

/// An EOT file (version 2.1, empty names) holding `font`, with `flags`.
fn eot(font: &[u8], flags: u32, fs_type: u16) -> Vec<u8> {
    let mut header = vec![0u8; 82];
    // Five name fields after the fixed header: a padding word, then a zero size.
    header.extend_from_slice(&[0u8; 20]);
    let size = (header.len() + font.len()) as u32;
    header[0..4].copy_from_slice(&size.to_le_bytes());
    header[4..8].copy_from_slice(&(font.len() as u32).to_le_bytes());
    header[8..12].copy_from_slice(&0x0002_0001u32.to_le_bytes());
    header[12..16].copy_from_slice(&flags.to_le_bytes());
    header[32..34].copy_from_slice(&fs_type.to_le_bytes());
    header[34..36].copy_from_slice(&0x504Cu16.to_le_bytes());
    header.extend_from_slice(font);
    header
}

#[test]
fn plain_fonts_pass_through() {
    assert_eq!(unwrap(CALADEA, None).unwrap(), CALADEA);
}

#[test]
fn unwraps_eot() {
    assert_eq!(unwrap(&eot(CALADEA, 0, 0), None).unwrap(), CALADEA);
}

#[test]
fn decrypts_xor_encrypted_eot() {
    let encrypted: Vec<u8> = CALADEA.iter().map(|b| b ^ 0x50).collect();
    let file = eot(&encrypted, 0x1000_0000, 0);
    assert_eq!(unwrap(&file, None).unwrap(), CALADEA);
}

/// The glyph `c` maps to, and the glyph count.
fn glyph_of(sfnt: &[u8], c: char) -> (u32, u16) {
    use skrifa::MetadataProvider;
    let font = FontRef::new(sfnt).unwrap();
    (
        font.charmap().map(c).unwrap().to_u32(),
        font.maxp().unwrap().num_glyphs(),
    )
}

#[test]
fn decompresses_mtx_compressed_eot() {
    let plain = unwrap(&eot(HEBREW_MTX, 0x4, 0), None).unwrap();
    assert_eq!(glyph_of(&plain, '\u{05D0}'), glyph_of(HEBREW, '\u{05D0}'));
    // Encrypted after compression.
    let encrypted: Vec<u8> = HEBREW_MTX.iter().map(|b| b ^ 0x50).collect();
    let both = unwrap(&eot(&encrypted, 0x4 | 0x1000_0000, 0), None).unwrap();
    assert_eq!(both, plain);
}

#[test]
fn rejects_damaged_compressed_eot() {
    let file = eot(b"MTX-compressed font data", 0x4, 0);
    assert_eq!(unwrap(&file, None), Err(UnwrapError::Unrecognized));
    let truncated = eot(&HEBREW_MTX[..HEBREW_MTX.len() / 2], 0x4, 0);
    assert_eq!(unwrap(&truncated, None), Err(UnwrapError::Unrecognized));
}

#[test]
fn undoes_ecma_obfuscation_with_the_part_name() {
    // Each of the first 32 bytes XOR'd with the GUID's bytes, last first.
    let key = [
        0x0F, 0x1E, 0x2D, 0x3C, 0x4B, 0x5A, 0x69, 0x78, 0x87, 0x96, 0xA5, 0xB4, 0xC3, 0xD2, 0xE1,
        0xF0,
    ];
    let mut obfuscated = CALADEA.to_vec();
    for (i, b) in obfuscated.iter_mut().take(32).enumerate() {
        *b ^= key[15 - i % 16];
    }
    let part = format!("/ppt/fonts/{GUID}.fntdata");
    assert_eq!(part_name_key(&part), GUID);
    assert_eq!(
        unwrap(&obfuscated, Some(part_name_key(&part))).unwrap(),
        CALADEA
    );
    assert_eq!(unwrap(&obfuscated, None), Err(UnwrapError::Unrecognized));
}

#[test]
fn rejects_other_bytes() {
    assert_eq!(
        unwrap(b"not a font at all", Some(GUID)),
        Err(UnwrapError::Unrecognized)
    );
    assert_eq!(unwrap(&[], None), Err(UnwrapError::Unrecognized));
}

#[test]
fn reads_embedding_permissions() {
    assert_eq!(embedding(&with_fs_type(CALADEA, 0)), Embedding::Installable);
    assert_eq!(
        embedding(&with_fs_type(CALADEA, 0x0002)),
        Embedding::Restricted
    );
    assert_eq!(
        embedding(&with_fs_type(CALADEA, 0x0004)),
        Embedding::PreviewPrint
    );
    assert_eq!(
        embedding(&with_fs_type(CALADEA, 0x0008)),
        Embedding::Editable
    );
    // The least restrictive bit set wins.
    assert_eq!(
        embedding(&with_fs_type(CALADEA, 0x000C)),
        Embedding::Editable
    );
    // Bitmap-only embedding gives the engine nothing to draw.
    assert_eq!(
        embedding(&with_fs_type(CALADEA, 0x0208)),
        Embedding::Restricted
    );
}

#[test]
fn unreadable_permissions_are_restricted() {
    // Starts like a TrueType file but is not one: no permission can be read.
    assert_eq!(
        embedding(b"\x00\x01\x00\x00 not a font"),
        Embedding::Restricted
    );
}

#[test]
fn deobfuscates_when_obfuscation_leaves_the_header_tag_alone() {
    // A GUID whose last four bytes are zero leaves the first four font bytes
    // as they were, so they still look like a font's.
    const ZERO_TAIL: &str = "{12345678-1234-4234-8234-123400000000}";
    let key = [
        0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x42, 0x34, 0x82, 0x34, 0x12, 0x34, 0x00, 0x00, 0x00,
        0x00,
    ];
    let mut obfuscated = CALADEA.to_vec();
    for (i, b) in obfuscated.iter_mut().take(32).enumerate() {
        *b ^= key[15 - i % 16];
    }
    assert_eq!(&obfuscated[..4], &CALADEA[..4]);
    assert_eq!(unwrap(&obfuscated, Some(ZERO_TAIL)).unwrap(), CALADEA);
}

#[test]
fn legacy_os2_versions_ignore_the_bitmap_only_bit() {
    let mut font = with_fs_type(CALADEA, 0x0208);
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let os2 = (0..tables)
        .map(|i| 12 + i * 16)
        .find(|&record| &font[record..record + 4] == b"OS/2")
        .map(|record| u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()))
        .unwrap() as usize;
    font[os2..os2 + 2].copy_from_slice(&1u16.to_be_bytes());
    assert_eq!(embedding(&font), Embedding::Editable);
}
