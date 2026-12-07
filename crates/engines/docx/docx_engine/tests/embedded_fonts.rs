//! Word embeds fonts as obfuscated `.odttf` parts keyed by `w:fontKey`.
//! The embedded-font reader in `pptx_engine::font::embedding` takes that
//! key, so documents can read their fonts the way presentations do once
//! the DOCX engine reads `w:embedRegular` and its siblings.

use pptx_engine::font::embedding::{self, Embedding};

const CALADEA: &[u8] = include_bytes!("../../../pptx/pptx_engine/fonts/Caladea-Regular.ttf");
/// A `w:embedRegular/@w:fontKey`, as Word writes it.
const FONT_KEY: &str = "{A1B2C3D4-E5F6-0718-293A-4B5C6D7E8F90}";

#[test]
fn unwraps_an_odttf_part_with_its_font_key() {
    let key: [u8; 16] = [
        0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6, 0x07, 0x18, 0x29, 0x3A, 0x4B, 0x5C, 0x6D, 0x7E, 0x8F,
        0x90,
    ];
    let mut odttf = CALADEA.to_vec();
    for (i, b) in odttf.iter_mut().take(32).enumerate() {
        *b ^= key[15 - i % 16];
    }
    let sfnt = embedding::unwrap(&odttf, Some(FONT_KEY)).unwrap();
    assert_eq!(sfnt, CALADEA);
    assert_eq!(embedding::embedding(&sfnt), Embedding::Installable);
}
