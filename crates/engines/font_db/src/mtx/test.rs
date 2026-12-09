//! The decoder against fonts compressed by sfntly's MTX encoder (`sfnttool
//! -e -x`, the font data of the EOT it writes), and against damage.

use super::*;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};

const HEBREW: &[u8] = include_bytes!("../../../pptx/pptx_engine/fonts/NotoSansHebrew-Regular.ttf");
const HEBREW_MTX: &[u8] = include_bytes!("testdata/NotoSansHebrew-Regular.mtx");
const CARLITO: &[u8] = include_bytes!("../../../pptx/pptx_engine/fonts/Carlito-Regular.ttf");
const CARLITO_MTX: &[u8] = include_bytes!("testdata/Carlito-Regular.mtx");

#[derive(Default)]
struct Record(Vec<String>);

impl OutlinePen for Record {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("M{x},{y}"));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(format!("L{x},{y}"));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.push(format!("Q{a},{b},{x},{y}"));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.push(format!("C{a},{b},{c},{d},{x},{y}"));
    }
    fn close(&mut self) {
        self.0.push("Z".into());
    }
}

/// Each glyph's outline commands and advance.
type Glyphs = Vec<(Vec<String>, Option<f32>)>;

/// Every glyph's outline and advance, and the character map.
fn drawing(sfnt: &[u8]) -> (Glyphs, Vec<(u32, u32)>) {
    let font = FontRef::new(sfnt).unwrap();
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let glyphs = font
        .outline_glyphs()
        .iter()
        .map(|(id, glyph)| {
            let mut pen = Record::default();
            glyph
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                    &mut pen,
                )
                .unwrap();
            (pen.0, metrics.advance_width(id))
        })
        .collect();
    let cmap = font
        .charmap()
        .mappings()
        .map(|(c, g)| (c, g.to_u32()))
        .collect();
    (glyphs, cmap)
}

#[test]
fn decodes_sfntly_compressed_fonts() {
    for (mtx, original) in [(HEBREW_MTX, HEBREW), (CARLITO_MTX, CARLITO)] {
        let sfnt = decompress(mtx).unwrap();
        // Composite glyphs (Carlito's accented letters) included.
        assert_eq!(drawing(&sfnt), drawing(original));
    }
}

#[test]
fn rejects_truncated_and_damaged_data() {
    for len in (0..HEBREW_MTX.len()).step_by(97) {
        assert_eq!(decompress(&HEBREW_MTX[..len]), None, "{len} bytes");
    }
    // Damage anywhere may decode to some font or to none, but never panics.
    let mut seed = 7u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    for _ in 0..300 {
        let mut damaged = HEBREW_MTX.to_vec();
        for _ in 0..1 + next() % 4 {
            let at = next() % damaged.len();
            damaged[at] ^= 1 << (next() % 8);
        }
        let _ = decompress(&damaged);
    }
    for _ in 0..2_000 {
        let garbage: Vec<u8> = (0..next() % 300).map(|_| next() as u8).collect();
        let _ = decompress(&garbage);
    }
}
