//! Font database: registration, family matching, metrics, kerning, outlines.
//!
//! Presentations name fonts the engine cannot ship (Calibri, Arial...). Each
//! request is mapped to a registered face through a substitution table of
//! metric-compatible replacements, so line breaks match the original layout.

pub mod arabic;
pub mod embedding;
pub mod shaping;
mod symbols;

use crate::path::{Path, Point};
use skrifa::instance::{Location, LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::tables::cmap::{CmapSubtable, PlatformId};
use skrifa::raw::tables::gpos::{PairPos, PositionSubtables};
use skrifa::raw::tables::kern::SubtableKind;
use skrifa::raw::types::Tag;
use skrifa::raw::{FileRef, FontRef, Offset, TableProvider};
use skrifa::{GlyphId, MetadataProvider};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
pub use symbols::{SymbolFont, remap_symbol};

/// Identifies a registered face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceId(pub u32);

/// Vertical metrics of a face, in em units (fractions of the font size).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceMetrics {
    /// Ascent above the baseline (positive).
    pub ascent: f32,
    /// Descent below the baseline (positive).
    pub descent: f32,
    /// Extra line gap.
    pub line_gap: f32,
    /// Windows ascent (OS/2 `usWinAscent`).
    pub win_ascent: f32,
    /// Windows descent (OS/2 `usWinDescent`).
    pub win_descent: f32,
    /// Underline offset below the baseline (positive = below).
    pub underline_pos: f32,
    /// Underline thickness.
    pub underline_thickness: f32,
    /// Strikeout offset above the baseline.
    pub strike_pos: f32,
    /// Strikeout thickness.
    pub strike_thickness: f32,
    /// Height of capitals.
    pub cap_height: f32,
    /// Top of the tall lowercase letters (b, d, l), which rise above the
    /// capitals: where text's ink usually begins.
    pub ascender_top: f32,
}

#[derive(Clone)]
struct FaceData {
    data: Arc<Vec<u8>>,
    index: u32,
    family: String,
    family_lower: String,
    bold: bool,
    italic: bool,
    metrics: FaceMetrics,
    /// Where on a variable font's axes this face sits (empty for a static
    /// font, and for a variable font's default instance).
    location: Location,
    /// Horizontal scale of a synthetic condensed face (1 for real faces):
    /// advances, kerning, and outlines are narrowed by it.
    scale_x: f32,
    /// Embedded in the document a [`FontDb::with_document_faces`] database
    /// serves: preferred over any other face of its family.
    document: bool,
}

/// Arial Narrow's stand-in: Liberation Sans condensed to Arial Narrow's
/// widths (its advances are Arial's times 0.82), as `(family, base, scale)`.
/// Liberation Sans Narrow itself is GPLv2-only, so it is not bundled.
pub const SYNTHETIC_CONDENSED: &[(&str, &str, f32)] =
    &[("Liberation Sans Narrow", "Liberation Sans", 0.82)];

/// The result of matching a requested font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontChoice {
    /// The face to use.
    pub face: FaceId,
    /// Embolden outlines because no bold face exists.
    pub synthetic_bold: bool,
    /// Slant outlines because no italic face exists.
    pub synthetic_italic: bool,
}

/// Glyph outlines by (face, glyph); `None` for glyphs without one.
type OutlineCache = HashMap<(u32, u16), Option<Arc<Path>>>;

/// A set of registered faces plus glyph caches.
pub struct FontDb {
    /// Unique per database, so a document's cached overlay knows which
    /// base it was built from.
    id: u64,
    /// Whether this database is a document's overlay of another.
    document_layer: bool,
    faces: Vec<FaceData>,
    outlines: Mutex<OutlineCache>,
    kerning: Mutex<HashMap<(u32, u16, u16), f32>>,
    /// Advances of variable-font instances (em units), which are costly to
    /// compute one glyph at a time.
    varied_advances: Mutex<HashMap<(u32, u16), f32>>,
    missing: Mutex<Vec<String>>,
    /// Faces parsed for shaping and compiled shaping plans.
    shaping: shaping::ShapingCache,
}

/// Families with metric-compatible (or closest available) replacements,
/// keyed by lowercase family name, best first.
pub const SUBSTITUTES: &[(&str, &[&str])] = &[
    ("calibri", &["Carlito"]),
    ("calibri light", &["Carlito"]),
    ("cambria", &["Caladea"]),
    ("cambria math", &["Caladea"]),
    ("arial", &["Liberation Sans", "Arimo"]),
    ("helvetica", &["Liberation Sans", "Arimo"]),
    ("helvetica neue", &["Liberation Sans"]),
    (
        "arial narrow",
        &["Liberation Sans Narrow", "Liberation Sans"],
    ),
    ("arial black", &["Liberation Sans"]),
    ("times new roman", &["Liberation Serif", "Tinos"]),
    ("times", &["Liberation Serif", "Tinos"]),
    ("courier new", &["Liberation Mono", "Cousine"]),
    ("courier", &["Liberation Mono", "Cousine"]),
    ("consolas", &["Liberation Mono"]),
    ("lucida console", &["Liberation Mono"]),
    ("verdana", &["DejaVu Sans"]),
    // Tahoma is a narrow Verdana: about Arial's width.
    ("tahoma", &["Liberation Sans"]),
    ("segoe ui", &["Liberation Sans"]),
    ("segoe ui light", &["Liberation Sans"]),
    ("segoe ui semibold", &["Liberation Sans"]),
    ("aptos", &["Liberation Sans"]),
    ("aptos display", &["Liberation Sans"]),
    ("georgia", &["Gelasio", "Liberation Serif"]),
    ("garamond", &["Liberation Serif"]),
    ("book antiqua", &["Liberation Serif"]),
    ("palatino linotype", &["Liberation Serif"]),
    ("century", &["Liberation Serif"]),
    ("century schoolbook", &["Liberation Serif"]),
    ("trebuchet ms", &["Liberation Sans"]),
    // Wider than Arial but narrower than DejaVu Sans: PowerPoint-fitted
    // titles still fit in Liberation Sans and wrap in DejaVu Sans.
    ("century gothic", &["Liberation Sans"]),
    ("gill sans mt", &["Liberation Sans"]),
    ("franklin gothic book", &["Liberation Sans"]),
    ("franklin gothic medium", &["Liberation Sans"]),
    // The ClearType-collection families share Calibri's and Cambria's compact widths.
    ("corbel", &["Carlito"]),
    ("candara", &["Carlito"]),
    ("constantia", &["Caladea"]),
    ("lucida sans", &["DejaVu Sans"]),
    ("lucida sans unicode", &["DejaVu Sans"]),
    ("dejavu sans", &["DejaVu Sans"]),
    // Arabic and Hebrew families: their letters come from the Noto faces
    // (other characters fall back as for any face).
    ("simplified arabic", &["Noto Naskh Arabic"]),
    ("simplified arabic fixed", &["Noto Naskh Arabic"]),
    ("traditional arabic", &["Noto Naskh Arabic"]),
    ("arabic typesetting", &["Noto Naskh Arabic"]),
    ("sakkal majalla", &["Noto Naskh Arabic"]),
    ("aldhabi", &["Noto Naskh Arabic"]),
    ("urdu typesetting", &["Noto Naskh Arabic"]),
    ("microsoft uighur", &["Noto Naskh Arabic"]),
    ("andalus", &["Noto Naskh Arabic"]),
    ("arabic transparent", &["Noto Sans Arabic"]),
    ("geeza pro", &["Noto Sans Arabic"]),
    ("dubai", &["Noto Sans Arabic"]),
    ("david", &["Noto Serif Hebrew"]),
    ("frank ruehl", &["Noto Serif Hebrew"]),
    ("frankruehl", &["Noto Serif Hebrew"]),
    ("narkisim", &["Noto Sans Hebrew"]),
    ("miriam", &["Noto Sans Hebrew"]),
    ("gisha", &["Noto Sans Hebrew"]),
    ("levenim mt", &["Noto Sans Hebrew"]),
    ("aharoni", &["Noto Sans Hebrew"]),
    // Windows' Indic fonts: their letters come from the Noto faces (bundled
    // in native builds, fetched on demand in browsers).
    ("nirmala ui", &["Noto Sans Devanagari"]),
    ("mangal", &["Noto Sans Devanagari"]),
    ("kokila", &["Noto Sans Devanagari"]),
    ("aparajita", &["Noto Sans Devanagari"]),
    ("utsaah", &["Noto Sans Devanagari"]),
    ("sanskrit text", &["Noto Sans Devanagari"]),
    ("vrinda", &["Noto Sans Bengali"]),
    ("shonar bangla", &["Noto Sans Bengali"]),
    ("raavi", &["Noto Sans Gurmukhi"]),
    ("shruti", &["Noto Sans Gujarati"]),
    ("kalinga", &["Noto Sans Oriya"]),
    ("latha", &["Noto Sans Tamil"]),
    ("vijaya", &["Noto Sans Tamil"]),
    ("gautami", &["Noto Sans Telugu"]),
    ("vani", &["Noto Sans Telugu"]),
    ("tunga", &["Noto Sans Kannada"]),
    ("kartika", &["Noto Sans Malayalam"]),
];

/// Replacement for unknown sans-serif families.
pub const SANS_FALLBACK: &str = "Liberation Sans";
/// Replacement for unknown serif families.
pub const SERIF_FALLBACK: &str = "Liberation Serif";
/// Replacement for unknown monospaced families.
pub const MONO_FALLBACK: &str = "Liberation Mono";
/// Faces tried, in order, for characters the chosen face lacks.
const GLYPH_FALLBACKS: &[&str] = &[
    "DejaVu Sans",
    "Liberation Sans",
    "Carlito",
    "Liberation Serif",
];

/// Whether face 0 of a font file has the tables every face needs.
pub(crate) fn has_usable_face(data: &[u8]) -> bool {
    parse_face(data, 0).is_some()
}

/// The generic replacement for an unknown family, guessed from its name.
fn generic_fallback(lower: &str) -> &'static str {
    if lower.contains("mono") || lower.contains("courier") || lower.contains("code") {
        MONO_FALLBACK
    } else if lower.contains("serif") && !lower.contains("sans")
        || [
            "times",
            "roman",
            "garamond",
            "georgia",
            "book",
            "minion",
            "baskerville",
            "bodoni",
            "caslon",
        ]
        .iter()
        .any(|k| lower.contains(k))
    {
        SERIF_FALLBACK
    } else {
        SANS_FALLBACK
    }
}

/// How a requested family is drawn.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Resolution {
    /// A registered face of that family.
    Exact,
    /// The document's own embedded face.
    Embedded,
    /// Its metric-compatible (or closest) replacement from [`SUBSTITUTES`].
    Substitute {
        /// The family drawn instead.
        drawn_with: String,
    },
    /// The generic replacement for its kind (sans, serif, monospace).
    Fallback {
        /// The family drawn instead.
        drawn_with: String,
    },
}

/// The replacements [`SUBSTITUTES`] lists for a family, best first (empty
/// when it lists none), for hosts that load fonts on demand.
pub fn substitutes_for(family: &str) -> &'static [&'static str] {
    let lower = family.trim().to_lowercase();
    SUBSTITUTES
        .iter()
        .find(|(name, _)| *name == lower)
        .map_or(&[], |(_, subs)| *subs)
}

/// Parses face `index` of a font file, requiring the tables every face needs.
fn parse_face(data: &[u8], index: u32) -> Option<FontRef<'_>> {
    let font = FontRef::from_index(data, index).ok()?;
    let upem = font.head().ok()?.units_per_em();
    (font.hhea().is_ok()
        && font.maxp().is_ok()
        && font.hmtx().is_ok()
        && (16..=16384).contains(&upem))
    .then_some(font)
}

fn units_per_em(font: &FontRef<'_>) -> f32 {
    font.head()
        .map_or(1.0, |h| f32::from(h.units_per_em().max(1)))
}

/// OS/2 `fsSelection` bits.
const ITALIC: u16 = 1 << 0;
const BOLD: u16 = 1 << 5;
const USE_TYPO_METRICS: u16 = 1 << 7;
const OBLIQUE: u16 = 1 << 9;

fn selection(font: &FontRef<'_>) -> (u16, u16) {
    font.os2()
        .map_or((0, 0), |os2| (os2.version(), os2.fs_selection().bits()))
}

/// Ascender, descender, and line gap in font units, chosen the way FreeType
/// does: typographic metrics when the font asks for them, else `hhea` with
/// OS/2 fallbacks for zero values.
fn vertical_metrics(font: &FontRef<'_>) -> (i16, i16, i16) {
    let os2 = font.os2().ok();
    let (version, flags) = selection(font);
    if let Some(os2) = &os2
        && version >= 4
        && flags & USE_TYPO_METRICS != 0
    {
        return (
            os2.s_typo_ascender(),
            os2.s_typo_descender(),
            os2.s_typo_line_gap(),
        );
    }
    let (h_asc, h_desc, h_gap) = font.hhea().map_or((0, 0, 0), |h| {
        (
            h.ascender().to_i16(),
            h.descender().to_i16(),
            h.line_gap().to_i16(),
        )
    });
    let (mut asc, mut desc, mut gap) = (h_asc, h_desc, h_gap);
    if let Some(os2) = &os2 {
        if asc == 0 {
            asc = match os2.s_typo_ascender() {
                0 => os2.us_win_ascent() as i16,
                v => v,
            };
        }
        if desc == 0 {
            desc = match os2.s_typo_descender() {
                0 => (os2.us_win_descent() as i16).wrapping_neg(),
                v => v,
            };
        }
        // The line gap falls back when the ascender or descender is zero.
        if h_asc == 0 || h_desc == 0 {
            gap = if os2.s_typo_ascender() != 0 || os2.s_typo_descender() != 0 {
                os2.s_typo_line_gap()
            } else {
                0
            };
        }
    }
    (asc, desc, gap)
}

/// A script's characters, with its faces for serif and for sans-serif
/// text, each in order.
type ScriptFaces = (
    fn(char) -> bool,
    &'static [&'static str],
    &'static [&'static str],
);

/// Faces for Arabic, Hebrew and Indic letters, tried before the others.
const SCRIPT_FALLBACKS: &[ScriptFaces] = &[
    (
        is_arabic,
        &["Noto Naskh Arabic", "Noto Sans Arabic"],
        &["Noto Sans Arabic", "Noto Naskh Arabic"],
    ),
    (
        is_hebrew,
        &["Noto Serif Hebrew", "Noto Sans Hebrew"],
        &["Noto Sans Hebrew", "Noto Serif Hebrew"],
    ),
    indic(
        |c| matches!(c as u32, 0x0900..=0x097F | 0xA8E0..=0xA8FF | 0x1CD0..=0x1CFF),
        &["Noto Sans Devanagari"],
    ),
    indic(
        |c| matches!(c as u32, 0x0980..=0x09FF),
        &["Noto Sans Bengali"],
    ),
    indic(
        |c| matches!(c as u32, 0x0A00..=0x0A7F),
        &["Noto Sans Gurmukhi"],
    ),
    indic(
        |c| matches!(c as u32, 0x0A80..=0x0AFF),
        &["Noto Sans Gujarati"],
    ),
    indic(
        |c| matches!(c as u32, 0x0B00..=0x0B7F),
        &["Noto Sans Oriya"],
    ),
    indic(
        |c| matches!(c as u32, 0x0B80..=0x0BFF),
        &["Noto Sans Tamil"],
    ),
    indic(
        |c| matches!(c as u32, 0x0C00..=0x0C7F),
        &["Noto Sans Telugu"],
    ),
    indic(
        |c| matches!(c as u32, 0x0C80..=0x0CFF),
        &["Noto Sans Kannada"],
    ),
    indic(
        |c| matches!(c as u32, 0x0D00..=0x0D7F),
        &["Noto Sans Malayalam"],
    ),
];

/// An Indic script, whose one bundled face draws serif and sans text alike.
const fn indic(is: fn(char) -> bool, faces: &'static [&'static str]) -> ScriptFaces {
    (is, faces, faces)
}

fn is_arabic(c: char) -> bool {
    matches!(c as u32, 0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

fn is_hebrew(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x05FF | 0xFB1D..=0xFB4F)
}

/// Whether a bundled family draws serif letters.
fn is_serif_family(family_lower: &str) -> bool {
    ["serif", "caladea", "tinos", "gelasio", "naskh"]
        .iter()
        .any(|k| family_lower.contains(k))
        && !family_lower.contains("sans")
}

fn read_metrics(font: &FontRef<'_>) -> FaceMetrics {
    let upem = units_per_em(font);
    let (ascender, descender, line_gap) = vertical_metrics(font);
    let os2 = font.os2().ok();
    let (win_ascent, win_descent) =
        os2.as_ref()
            .map_or((f32::from(ascender), f32::from(descender).abs()), |os2| {
                (
                    f32::from(os2.us_win_ascent() as i16),
                    f32::from(os2.us_win_descent() as i16).abs(),
                )
            });
    let underline = font.post().ok().map(|post| {
        (
            post.underline_position().to_i16(),
            post.underline_thickness().to_i16(),
        )
    });
    let strike = os2
        .as_ref()
        .map(|os2| (os2.y_strikeout_position(), os2.y_strikeout_size()));
    let cap_height = os2
        .as_ref()
        .and_then(|os2| os2.s_cap_height())
        .map_or(0.7, |h| f32::from(h) / upem);
    FaceMetrics {
        ascent: f32::from(ascender) / upem,
        descent: f32::from(descender).abs() / upem,
        line_gap: f32::from(line_gap).max(0.0) / upem,
        win_ascent: win_ascent / upem,
        win_descent: win_descent / upem,
        underline_pos: underline.map_or(0.1, |(pos, _)| -f32::from(pos) / upem),
        underline_thickness: underline.map_or(0.05, |(_, t)| f32::from(t).max(1.0) / upem),
        strike_pos: strike.map_or(0.26, |(pos, _)| f32::from(pos) / upem),
        strike_thickness: strike.map_or(0.05, |(_, t)| f32::from(t).max(1.0) / upem),
        cap_height,
        ascender_top: glyph_top(font, 'd').map_or(cap_height, |top| top / upem),
    }
}

/// The top of a letter's outline, in font units.
fn glyph_top(font: &FontRef<'_>, letter: char) -> Option<f32> {
    let glyph = font.charmap().map(letter)?;
    let bounds = font
        .glyph_metrics(Size::unscaled(), LocationRef::default())
        .bounds(glyph)?;
    (bounds.y_max > 0.0).then_some(bounds.y_max)
}

/// Bold by `fsSelection` or by a weight class of 600 or more.
fn is_bold(font: &FontRef<'_>) -> bool {
    let (_, flags) = selection(font);
    let weight = font.os2().map_or(400, |os2| os2.us_weight_class());
    flags & BOLD != 0 || weight >= 600
}

/// Italic or oblique by `fsSelection`, or slanted by a nonzero italic angle.
fn is_italic(font: &FontRef<'_>) -> bool {
    let (version, flags) = selection(font);
    let angle = font.post().map_or(0.0, |post| post.italic_angle().to_f32());
    flags & ITALIC != 0 || (version >= 4 && flags & OBLIQUE != 0) || angle != 0.0
}

fn family_name(font: &FontRef<'_>) -> Option<String> {
    let name = font.name().ok()?;
    let storage = name.string_data().as_bytes();
    // Prefer the typographic family (16), then the legacy family (1), from
    // Unicode or Windows symbol/BMP records, in table order.
    for id in [16u16, 1] {
        let found = name
            .name_record()
            .iter()
            .filter(|n| {
                n.name_id().to_u16() == id
                    && (n.platform_id() == 0 || (n.platform_id() == 3 && n.encoding_id() <= 1))
            })
            .find_map(|n| {
                let start = n.string_offset().to_usize();
                let bytes = storage.get(start..start + usize::from(n.length()))?;
                let units: Vec<u16> = bytes
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16(&units).ok()
            });
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The glyph for `ch` from the first Unicode `cmap` subtable that maps it.
fn glyph_index(font: &FontRef<'_>, ch: char) -> Option<u16> {
    let cmap = font.cmap().ok()?;
    for record in cmap.encoding_records() {
        let Ok(subtable) = record.subtable(cmap.offset_data()) else {
            continue;
        };
        let unicode = match record.platform_id() {
            PlatformId::Unicode => true,
            PlatformId::Windows => {
                record.encoding_id() == 1
                    || (record.encoding_id() == 10
                        && matches!(
                            subtable,
                            CmapSubtable::Format12(_) | CmapSubtable::Format13(_)
                        ))
            }
            _ => false,
        };
        if !unicode {
            continue;
        }
        // Glyph 0 is "not mapped": a later Unicode subtable may still have one.
        if let Some(glyph) = subtable.map_codepoint(ch).filter(|g| g.to_u32() != 0) {
            return u16::try_from(glyph.to_u32()).ok();
        }
    }
    None
}

/// Horizontal advance of a glyph in font units.
fn glyph_advance(font: &FontRef<'_>, glyph: u16) -> Option<u16> {
    let glyphs = font.maxp().ok()?.num_glyphs();
    if glyph >= glyphs {
        return None;
    }
    font.hmtx().ok()?.advance(GlyphId::new(u32::from(glyph)))
}

/// Source of [`FontDb`] ids.
static NEXT_DB_ID: AtomicU64 = AtomicU64::new(1);

impl Default for FontDb {
    fn default() -> Self {
        Self {
            id: NEXT_DB_ID.fetch_add(1, Ordering::Relaxed),
            document_layer: false,
            faces: Vec::new(),
            outlines: Mutex::default(),
            kerning: Mutex::default(),
            varied_advances: Mutex::default(),
            missing: Mutex::default(),
            shaping: shaping::ShapingCache::default(),
        }
    }
}

/// A font embedded in a document, unwrapped to OpenType, for the face it
/// provides.
#[derive(Clone, Debug)]
pub struct DocumentFace {
    /// The family the document names it by.
    pub family: String,
    /// The style slot the document puts it in.
    pub bold: bool,
    /// The style slot the document puts it in.
    pub italic: bool,
    /// The OpenType bytes.
    pub data: Arc<Vec<u8>>,
}

impl FontDb {
    /// An empty database.
    pub fn new() -> Self {
        Self::default()
    }

    /// Identifies this database's current face set: its id and face count
    /// (faces are only ever added).
    pub fn revision(&self) -> (u64, usize) {
        (self.id, self.faces.len())
    }

    /// Whether this database is a document's overlay (see
    /// [`Self::with_document_faces`]).
    pub fn is_document_layer(&self) -> bool {
        self.document_layer
    }

    /// A database with this one's faces plus a document's embedded faces,
    /// which win over every other face of their family. The font files
    /// are shared, not copied; glyph caches start empty.
    pub fn with_document_faces(&self, faces: &[DocumentFace]) -> FontDb {
        let mut db = FontDb {
            document_layer: true,
            faces: self.faces.clone(),
            ..FontDb::default()
        };
        for face in faces {
            let Some(parsed) = parse_face(&face.data, 0) else {
                continue;
            };
            let entry = FaceData {
                family_lower: face.family.to_lowercase(),
                family: face.family.clone(),
                bold: face.bold,
                italic: face.italic,
                metrics: read_metrics(&parsed),
                location: Location::default(),
                data: Arc::clone(&face.data),
                index: 0,
                scale_x: 1.0,
                document: true,
            };
            db.faces.push(entry);
        }
        db
    }

    /// The process-wide database with the bundled fonts (native builds).
    #[cfg(feature = "embedded-fonts")]
    pub fn global() -> &'static FontDb {
        static DB: std::sync::OnceLock<FontDb> = std::sync::OnceLock::new();
        DB.get_or_init(|| {
            let mut db = FontDb::new();
            embedded::register_bundled(&mut db);
            db
        })
    }

    /// Registers all faces in a TTF/OTF/TTC, WOFF or WOFF2 file. A variable
    /// font is entered once per style it can draw (regular and bold weights,
    /// upright and italic), each at its place on the font's axes. Returns
    /// the new face ids.
    pub fn register(&mut self, data: Vec<u8>) -> Vec<FaceId> {
        let data = match font_db::woff::to_sfnt(&data) {
            Some(std::borrow::Cow::Owned(sfnt)) => sfnt,
            Some(std::borrow::Cow::Borrowed(_)) => data,
            None => return Vec::new(),
        };
        let data = Arc::new(data);
        let count = match FileRef::new(&data) {
            Ok(FileRef::Collection(collection)) => collection.len(),
            _ => 1,
        };
        let mut ids = Vec::new();
        for index in 0..count {
            let Some(face) = parse_face(&data, index) else {
                continue;
            };
            let Some(family) = family_name(&face) else {
                continue;
            };
            let metrics = read_metrics(&face);
            for instance in instances(&face) {
                let entry = FaceData {
                    family_lower: family.to_lowercase(),
                    family: family.clone(),
                    bold: instance.bold,
                    italic: instance.italic,
                    metrics,
                    location: instance.location,
                    scale_x: 1.0,
                    data: Arc::clone(&data),
                    index,
                    document: false,
                };
                let id = FaceId(self.faces.len() as u32);
                self.faces.push(entry);
                ids.push(id);
            }
        }
        ids
    }

    /// Registers `family` as every face of `base` narrowed horizontally by
    /// `scale_x` (vertical metrics unchanged). Returns the new face ids.
    pub fn register_condensed(&mut self, family: &str, base: &str, scale_x: f32) -> Vec<FaceId> {
        let base = base.to_lowercase();
        let derived: Vec<FaceData> = self
            .faces
            .iter()
            .filter(|f| f.family_lower == base && f.scale_x == 1.0)
            .map(|f| FaceData {
                data: Arc::clone(&f.data),
                index: f.index,
                family: family.to_owned(),
                family_lower: family.to_lowercase(),
                bold: f.bold,
                italic: f.italic,
                metrics: f.metrics,
                location: f.location.clone(),
                scale_x: scale_x * f.scale_x,
                document: false,
            })
            .collect();
        derived
            .into_iter()
            .map(|f| {
                let id = FaceId(self.faces.len() as u32);
                self.faces.push(f);
                id
            })
            .collect()
    }

    /// Registers the synthetic condensed faces ([`SYNTHETIC_CONDENSED`])
    /// whose base faces are registered.
    pub fn register_synthetic(&mut self) {
        for (family, base, scale) in SYNTHETIC_CONDENSED {
            if !self.has_family(family) {
                self.register_condensed(family, base, *scale);
            }
        }
    }

    /// Number of registered faces.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// Whether no faces are registered.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Family name of a face.
    pub fn family(&self, id: FaceId) -> &str {
        &self.faces[id.0 as usize].family
    }

    /// Metrics of a face.
    pub fn metrics(&self, id: FaceId) -> FaceMetrics {
        self.faces[id.0 as usize].metrics
    }

    /// The font file a face comes from and the face's index in it (for
    /// tables the database does not read itself, such as `MATH`).
    pub fn face_data(&self, id: FaceId) -> Option<(&[u8], u32)> {
        self.faces
            .get(id.0 as usize)
            .map(|f| (f.data.as_slice(), f.index))
    }

    /// Whether a family is registered (case-insensitive).
    pub fn has_family(&self, family: &str) -> bool {
        let f = family.to_lowercase();
        self.faces.iter().any(|x| x.family_lower == f)
    }

    /// Families that were requested but resolved to a substitute or fallback.
    pub fn missing_families(&self) -> Vec<String> {
        self.missing.lock().map(|m| m.clone()).unwrap_or_default()
    }

    /// Records families as missing (carried over from an earlier database).
    pub(crate) fn note_missing_all(&self, families: &[String]) {
        for family in families {
            self.note_missing(family);
        }
    }

    fn note_missing(&self, family: &str) {
        if let Ok(mut m) = self.missing.lock()
            && !m.iter().any(|x| x.eq_ignore_ascii_case(family))
        {
            m.push(family.to_owned());
        }
    }

    fn best_in_family(&self, family_lower: &str, bold: bool, italic: bool) -> Option<FontChoice> {
        let mut best: Option<(u32, FaceId, &FaceData)> = None;
        for (i, f) in self.faces.iter().enumerate() {
            if f.family_lower != family_lower {
                continue;
            }
            // A document's own face beats any style match from elsewhere.
            let score = u32::from(!f.document) * 4
                + u32::from(f.bold != bold) * 2
                + u32::from(f.italic != italic);
            if best.is_none_or(|(s, _, _)| score < s) {
                best = Some((score, FaceId(i as u32), f));
            }
        }
        best.map(|(_, id, f)| FontChoice {
            face: id,
            synthetic_bold: bold && !f.bold,
            synthetic_italic: italic && !f.italic,
        })
    }

    /// Picks a face for `family`, applying substitutions and fallbacks.
    /// Returns `None` only when the database is empty.
    pub fn select(&self, family: &str, bold: bool, italic: bool) -> Option<FontChoice> {
        let lower = family.trim().to_lowercase();
        if let Some(c) = self.best_in_family(&lower, bold, italic) {
            return Some(c);
        }
        if !lower.is_empty() && SymbolFont::from_family(&lower).is_none() {
            self.note_missing(family.trim());
        }
        if let Some((_, subs)) = SUBSTITUTES.iter().find(|(name, _)| *name == lower) {
            for s in *subs {
                if let Some(c) = self.best_in_family(&s.to_lowercase(), bold, italic) {
                    return Some(c);
                }
            }
        }
        let generic = generic_fallback(&lower);
        self.best_in_family(&generic.to_lowercase(), bold, italic)
            .or_else(|| {
                self.faces.first().map(|_| FontChoice {
                    face: FaceId(0),
                    synthetic_bold: bold,
                    synthetic_italic: italic,
                })
            })
    }

    /// How `family` would be drawn (the regular face), without noting it as
    /// missing: for font pickers and loaders.
    pub fn resolve(&self, family: &str) -> Resolution {
        let lower = family.trim().to_lowercase();
        if let Some(c) = self.best_in_family(&lower, false, false) {
            let document = self
                .faces
                .get(c.face.0 as usize)
                .is_some_and(|f| f.document);
            return if document {
                Resolution::Embedded
            } else {
                Resolution::Exact
            };
        }
        for sub in substitutes_for(&lower) {
            if let Some(c) = self.best_in_family(&sub.to_lowercase(), false, false) {
                return Resolution::Substitute {
                    drawn_with: self.family(c.face).to_owned(),
                };
            }
        }
        // As `select` does: the generic family, else the first face.
        let generic = generic_fallback(&lower);
        let family = self
            .best_in_family(&generic.to_lowercase(), false, false)
            .map(|c| self.family(c.face))
            .or_else(|| self.faces.first().map(|f| f.family.as_str()))
            .unwrap_or(generic);
        Resolution::Fallback {
            drawn_with: family.to_owned(),
        }
    }

    fn with_face<R>(&self, id: FaceId, f: impl FnOnce(&FontRef<'_>) -> R) -> Option<R> {
        self.with_face_at(id, |face, _| f(face))
    }

    /// Like `with_face`, also passing the face's place on the font's axes.
    fn with_face_at<R>(
        &self,
        id: FaceId,
        f: impl FnOnce(&FontRef<'_>, LocationRef<'_>) -> R,
    ) -> Option<R> {
        let fd = self.faces.get(id.0 as usize)?;
        let face = FontRef::from_index(&fd.data, fd.index).ok()?;
        Some(f(&face, LocationRef::from(&fd.location)))
    }

    /// Horizontal scale of a face (below 1 for a synthetic condensed face).
    fn scale_x(&self, id: FaceId) -> f32 {
        self.faces.get(id.0 as usize).map_or(1.0, |f| f.scale_x)
    }

    /// Glyph id for a character in a face.
    pub fn glyph(&self, id: FaceId, ch: char) -> Option<u16> {
        self.with_face(id, |f| glyph_index(f, ch))
            .flatten()
            .filter(|g| *g != 0)
    }

    /// Maps characters to glyphs and advances (em units) in one face parse.
    pub fn shape_chars(&self, id: FaceId, chars: &[char]) -> Vec<(Option<u16>, f32)> {
        let scale_x = self.scale_x(id);
        self.with_face_at(id, |f, location| {
            let upem = units_per_em(f) / scale_x;
            let advances = Advances::new(f, location);
            chars
                .iter()
                .map(|&c| {
                    let g = glyph_index(f, c).filter(|g| *g != 0);
                    let adv = g.and_then(|g| advances.get(f, g)).map_or(0.0, |a| a / upem);
                    (g, adv)
                })
                .collect()
        })
        .unwrap_or_else(|| chars.iter().map(|_| (None, 0.0)).collect())
    }

    /// Advance of a glyph in em units.
    pub fn advance(&self, id: FaceId, glyph: u16) -> f32 {
        let key = (id.0, glyph);
        if let Some(v) = self
            .varied_advances
            .lock()
            .ok()
            .and_then(|m| m.get(&key).copied())
        {
            return v;
        }
        let scale_x = self.scale_x(id);
        let measured = self.with_face_at(id, |f, location| {
            let advances = Advances::new(f, location);
            let em = advances
                .get(f, glyph)
                .map_or(0.0, |a| a * scale_x / units_per_em(f));
            (em, matches!(advances, Advances::Varied(_)))
        });
        let Some((em, varied)) = measured else {
            return 0.0;
        };
        if varied && let Ok(mut m) = self.varied_advances.lock() {
            if m.len() > 200_000 {
                m.clear();
            }
            m.insert(key, em);
        }
        em
    }

    /// A face (other than `prefer`) that has a glyph for `ch`: for Arabic
    /// and Hebrew a face of the script in `prefer`'s style (serif or sans),
    /// for Indic scripts the script's Noto face.
    pub fn fallback_for(
        &self,
        ch: char,
        prefer: FaceId,
        bold: bool,
        italic: bool,
    ) -> Option<FontChoice> {
        let preferred = self.faces.get(prefer.0 as usize);
        let serif = preferred.is_some_and(|f| is_serif_family(&f.family_lower));
        // The fallback matches the preferred face's own weight and slant too
        // (a bold face is not synthetic bold).
        let bold = bold || preferred.is_some_and(|f| f.bold);
        let italic = italic || preferred.is_some_and(|f| f.italic);
        let script = SCRIPT_FALLBACKS
            .iter()
            .find(|(is, _, _)| is(ch))
            .map_or(&[][..], |(_, s, sans)| if serif { *s } else { *sans });
        for fam in script.iter().chain(GLYPH_FALLBACKS) {
            if let Some(c) = self.best_in_family(&fam.to_lowercase(), bold, italic)
                && c.face != prefer
                && self.glyph(c.face, ch).is_some()
            {
                return Some(c);
            }
        }
        (0..self.faces.len() as u32)
            .map(FaceId)
            .find(|&id| id != prefer && self.glyph(id, ch).is_some())
            .map(|face| FontChoice {
                face,
                synthetic_bold: bold,
                synthetic_italic: italic,
            })
    }

    /// Pair kerning between two glyphs, in em units (GPOS `kern`, else `kern` table).
    pub fn kerning(&self, id: FaceId, left: u16, right: u16) -> f32 {
        let key = (id.0, left, right);
        if let Some(v) = self.kerning.lock().ok().and_then(|m| m.get(&key).copied()) {
            return v;
        }
        let v = self
            .with_face(id, |f| pair_kerning(f, left, right))
            .unwrap_or(0.0)
            * self.scale_x(id);
        if let Ok(mut m) = self.kerning.lock() {
            if m.len() > 200_000 {
                m.clear();
            }
            m.insert(key, v);
        }
        v
    }

    /// Glyph outline in em units, y pointing down, origin on the baseline.
    pub fn outline(&self, id: FaceId, glyph: u16) -> Option<Arc<Path>> {
        let key = (id.0, glyph);
        if let Some(v) = self.outlines.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return v;
        }
        let scale_x = self.scale_x(id);
        let path = self
            .with_face_at(id, |f, location| {
                let mut b = OutlineBuilder {
                    path: Path::new(),
                    scale: 1.0 / units_per_em(f),
                    scale_x,
                    drawn: false,
                };
                let outline = f.outline_glyphs().get(GlyphId::new(u32::from(glyph)))?;
                let settings = DrawSettings::unhinted(Size::unscaled(), location);
                outline.draw(settings, &mut b).ok()?;
                // Glyphs without contours (spaces) have no outline.
                b.drawn.then(|| Arc::new(b.path))
            })
            .flatten();
        if let Ok(mut m) = self.outlines.lock() {
            if m.len() > 50_000 {
                m.clear();
            }
            m.insert(key, path.clone());
        }
        path
    }
}

/// One style a font file can draw: a static font's own, or a place on a
/// variable font's axes.
struct Instance {
    location: Location,
    bold: bool,
    italic: bool,
}

/// The weights a variable font's regular and bold are entered at, clamped
/// into its `wght` axis's range.
const INSTANCE_WEIGHTS: [f32; 2] = [400.0, 700.0];

/// The styles a face is entered as: itself for a static font; for a variable
/// font, its regular and its bold (weights clamped into its `wght` axis's
/// range; one face when both clamp to the same weight), each upright and
/// italic where an `ital` axis offers both.
fn instances(face: &FontRef<'_>) -> Vec<Instance> {
    let axes = face.axes();
    let wght = axes.iter().find(|a| a.tag() == Tag::new(b"wght"));
    let ital = axes.iter().find(|a| a.tag() == Tag::new(b"ital"));
    if wght.is_none() && ital.is_none() {
        return vec![Instance {
            location: Location::default(),
            bold: is_bold(face),
            italic: is_italic(face),
        }];
    }
    // (weight, bold role): regular and bold, each clamped into the `wght`
    // axis's range. The role, not the clamped weight, says which request a
    // face answers (a 600-900 font's regular is 600, its bold 700); targets
    // that clamp to one weight become one face with the regular role.
    let weights: Vec<(Option<f32>, bool)> = match &wght {
        Some(axis) => {
            let mut targets: Vec<(Option<f32>, bool)> = Vec::new();
            for (w, bold) in INSTANCE_WEIGHTS.iter().zip([false, true]) {
                let w = w.max(axis.min_value()).min(axis.max_value());
                if !targets.iter().any(|(t, _)| *t == Some(w)) {
                    targets.push((Some(w), bold));
                }
            }
            targets
        }
        None => vec![(None, is_bold(face))],
    };
    let slants: Vec<Option<f32>> = match &ital {
        Some(axis) if axis.min_value() <= 0.0 && axis.max_value() >= 1.0 => {
            vec![Some(0.0), Some(1.0)]
        }
        _ => vec![None],
    };
    let file_italic = is_italic(face);
    let mut out = Vec::new();
    for (weight, bold) in &weights {
        for slant in &slants {
            let mut settings: Vec<(&str, f32)> = Vec::new();
            if let Some(w) = weight {
                settings.push(("wght", *w));
            }
            if let Some(i) = slant {
                settings.push(("ital", *i));
            }
            out.push(Instance {
                location: axes.location(settings),
                bold: *bold,
                italic: slant.map_or(file_italic, |i| i >= 0.5),
            });
        }
    }
    out
}

/// Glyph advances in font units: the `hmtx` table at a static font's (or a
/// variable font's default) location, else with the font's variations.
enum Advances<'a> {
    Default,
    Varied(skrifa::metrics::GlyphMetrics<'a>),
}

impl<'a> Advances<'a> {
    fn new(face: &FontRef<'a>, location: LocationRef<'a>) -> Self {
        if location.coords().iter().all(|c| c.to_bits() == 0) {
            Advances::Default
        } else {
            Advances::Varied(face.glyph_metrics(Size::unscaled(), location))
        }
    }

    fn get(&self, face: &FontRef<'_>, glyph: u16) -> Option<f32> {
        match self {
            Advances::Default => glyph_advance(face, glyph).map(f32::from),
            Advances::Varied(metrics) => metrics.advance_width(GlyphId::new(u32::from(glyph))),
        }
    }
}

fn pair_kerning(face: &FontRef<'_>, left: u16, right: u16) -> f32 {
    let upem = units_per_em(face);
    let (l, r) = (
        GlyphId::new(u32::from(left)),
        GlyphId::new(u32::from(right)),
    );
    if let Some(total) = gpos_kerning(face, l, r) {
        return total as f32 / upem;
    }
    if let Ok(kern) = face.kern() {
        for st in kern.subtables().flatten() {
            if !st.is_horizontal() || st.is_variable() {
                continue;
            }
            let value = match st.kind() {
                Ok(SubtableKind::Format0(t)) => t.kerning(l, r),
                Ok(SubtableKind::Format2(t)) => t.kerning(l, r),
                Ok(SubtableKind::Format3(t)) => t.kerning(l, r),
                _ => None,
            };
            if let Some(v) = value {
                return v as f32 / upem;
            }
        }
    }
    0.0
}

/// The summed `kern`-feature pair adjustments of the first GPOS `kern`
/// feature that has any for this pair (one per lookup), in font units.
fn gpos_kerning(face: &FontRef<'_>, l: GlyphId, r: GlyphId) -> Option<i32> {
    let gpos = face.gpos().ok()?;
    let features = gpos.feature_list().ok()?;
    let lookups = gpos.lookup_list().ok()?.lookups();
    let kern = Tag::new(b"kern");
    for record in features.feature_records() {
        if record.feature_tag() != kern {
            continue;
        }
        let Ok(feature) = record.feature(features.offset_data()) else {
            continue;
        };
        let mut found = false;
        let mut total = 0i32;
        for index in feature.lookup_list_indices() {
            let Ok(lookup) = lookups.get(usize::from(index.get())) else {
                continue;
            };
            let Ok(PositionSubtables::Pair(subtables)) = lookup.subtables() else {
                continue;
            };
            // The first subtable with a value for the pair applies.
            if let Some(v) = subtables
                .iter()
                .flatten()
                .find_map(|pair| pair_value(&pair, l, r))
            {
                total += i32::from(v);
                found = true;
            }
        }
        if found {
            return Some(total);
        }
    }
    None
}

/// The x-advance adjustment a pair-positioning subtable gives `l` then `r`.
fn pair_value(pair: &PairPos<'_>, l: GlyphId, r: GlyphId) -> Option<i16> {
    match pair {
        PairPos::Format1(t) => {
            let first_index = t.coverage().ok()?.get(l)?;
            let set = t.pair_sets().get(usize::from(first_index)).ok()?;
            let record = set
                .pair_value_records()
                .iter()
                .flatten()
                .find(|rec| u32::from(rec.second_glyph().to_u16()) == r.to_u32())?;
            Some(record.value_record1().x_advance().unwrap_or(0))
        }
        PairPos::Format2(t) => {
            t.coverage().ok()?.get(l)?;
            let c1 = t.class_def1().ok()?.get(l);
            let c2 = t.class_def2().ok()?.get(r);
            let row = t.class1_records().get(usize::from(c1)).ok()?;
            let cell = row.class2_records().get(usize::from(c2)).ok()?;
            Some(cell.value_record1().x_advance().unwrap_or(0))
        }
    }
}

struct OutlineBuilder {
    path: Path,
    scale: f32,
    /// Extra horizontal scale (synthetic condensed faces).
    scale_x: f32,
    /// Whether any contour was drawn.
    drawn: bool,
}

impl OutlineBuilder {
    fn pt(&self, x: f32, y: f32) -> Point {
        Point::new(x * self.scale * self.scale_x, -y * self.scale)
    }
}

impl OutlinePen for OutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.drawn = true;
        self.path.move_to(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.path.line_to(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (c, p) = (self.pt(x1, y1), self.pt(x, y));
        self.path.quad_to(c, p);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, p) = (self.pt(x1, y1), self.pt(x2, y2), self.pt(x, y));
        self.path.cubic_to(a, b, p);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

/// The bundled font files, compiled in with the `embedded-fonts` feature
/// (always on wasm32, where the browser worker has no font directory).
#[cfg(any(feature = "embedded-fonts", target_arch = "wasm32"))]
pub mod embedded {
    /// Every bundled font file.
    pub const FONTS: &[&[u8]] = &[
        include_bytes!("../fonts/Carlito-Regular.ttf"),
        include_bytes!("../fonts/Carlito-Bold.ttf"),
        include_bytes!("../fonts/Carlito-Italic.ttf"),
        include_bytes!("../fonts/Carlito-BoldItalic.ttf"),
        include_bytes!("../fonts/Caladea-Regular.ttf"),
        include_bytes!("../fonts/Caladea-Bold.ttf"),
        include_bytes!("../fonts/Caladea-Italic.ttf"),
        include_bytes!("../fonts/Caladea-BoldItalic.ttf"),
        include_bytes!("../fonts/LiberationSans-Regular.ttf"),
        include_bytes!("../fonts/LiberationSans-Bold.ttf"),
        include_bytes!("../fonts/LiberationSans-Italic.ttf"),
        include_bytes!("../fonts/LiberationSans-BoldItalic.ttf"),
        include_bytes!("../fonts/LiberationSerif-Regular.ttf"),
        include_bytes!("../fonts/LiberationSerif-Bold.ttf"),
        include_bytes!("../fonts/LiberationSerif-Italic.ttf"),
        include_bytes!("../fonts/LiberationSerif-BoldItalic.ttf"),
        include_bytes!("../fonts/LiberationMono-Regular.ttf"),
        include_bytes!("../fonts/LiberationMono-Bold.ttf"),
        include_bytes!("../fonts/LiberationMono-Italic.ttf"),
        include_bytes!("../fonts/LiberationMono-BoldItalic.ttf"),
        include_bytes!("../fonts/DejaVuSans.ttf"),
        include_bytes!("../fonts/DejaVuSans-Bold.ttf"),
        include_bytes!("../fonts/STIXTwoMath-Regular.ttf"),
        include_bytes!("../fonts/NotoNaskhArabic-Regular.ttf"),
        include_bytes!("../fonts/NotoNaskhArabic-Bold.ttf"),
        include_bytes!("../fonts/NotoSansArabic-Regular.ttf"),
        include_bytes!("../fonts/NotoSansArabic-Bold.ttf"),
        include_bytes!("../fonts/NotoSerifHebrew-Regular.ttf"),
        include_bytes!("../fonts/NotoSerifHebrew-Bold.ttf"),
        include_bytes!("../fonts/NotoSansHebrew-Regular.ttf"),
        include_bytes!("../fonts/NotoSansHebrew-Bold.ttf"),
    ];

    /// Font files bundled only in native builds: browsers fetch these on
    /// demand instead, so the wasm module stays small.
    #[cfg(not(target_arch = "wasm32"))]
    pub const NATIVE_FONTS: &[&[u8]] = &[
        include_bytes!("../fonts/Gelasio-Regular.ttf"),
        include_bytes!("../fonts/Gelasio-Bold.ttf"),
        include_bytes!("../fonts/Gelasio-Italic.ttf"),
        include_bytes!("../fonts/Gelasio-BoldItalic.ttf"),
        include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf"),
        include_bytes!("../fonts/NotoSansDevanagari-Bold.ttf"),
        include_bytes!("../fonts/NotoSansBengali-Regular.ttf"),
        include_bytes!("../fonts/NotoSansBengali-Bold.ttf"),
        include_bytes!("../fonts/NotoSansGurmukhi-Regular.ttf"),
        include_bytes!("../fonts/NotoSansGurmukhi-Bold.ttf"),
        include_bytes!("../fonts/NotoSansGujarati-Regular.ttf"),
        include_bytes!("../fonts/NotoSansGujarati-Bold.ttf"),
        include_bytes!("../fonts/NotoSansOriya-Regular.ttf"),
        include_bytes!("../fonts/NotoSansOriya-Bold.ttf"),
        include_bytes!("../fonts/NotoSansTamil-Regular.ttf"),
        include_bytes!("../fonts/NotoSansTamil-Bold.ttf"),
        include_bytes!("../fonts/NotoSansTelugu-Regular.ttf"),
        include_bytes!("../fonts/NotoSansTelugu-Bold.ttf"),
        include_bytes!("../fonts/NotoSansKannada-Regular.ttf"),
        include_bytes!("../fonts/NotoSansKannada-Bold.ttf"),
        include_bytes!("../fonts/NotoSansMalayalam-Regular.ttf"),
        include_bytes!("../fonts/NotoSansMalayalam-Bold.ttf"),
    ];

    /// Registers the bundled fonts (native builds add [`NATIVE_FONTS`]) and
    /// the synthetic faces derived from them.
    pub fn register_bundled(db: &mut super::FontDb) {
        for data in FONTS {
            db.register(data.to_vec());
        }
        #[cfg(not(target_arch = "wasm32"))]
        for data in NATIVE_FONTS {
            db.register(data.to_vec());
        }
        db.register_synthetic();
    }
}

/// Font files a browser host should offer, keyed by the family they provide.
pub const BUNDLED_FONT_FILES: &[(&str, &str)] = &[
    ("Carlito", "Carlito-Regular.ttf"),
    ("Carlito", "Carlito-Bold.ttf"),
    ("Carlito", "Carlito-Italic.ttf"),
    ("Carlito", "Carlito-BoldItalic.ttf"),
    ("Caladea", "Caladea-Regular.ttf"),
    ("Caladea", "Caladea-Bold.ttf"),
    ("Caladea", "Caladea-Italic.ttf"),
    ("Caladea", "Caladea-BoldItalic.ttf"),
    ("Liberation Sans", "LiberationSans-Regular.ttf"),
    ("Liberation Sans", "LiberationSans-Bold.ttf"),
    ("Liberation Sans", "LiberationSans-Italic.ttf"),
    ("Liberation Sans", "LiberationSans-BoldItalic.ttf"),
    ("Liberation Serif", "LiberationSerif-Regular.ttf"),
    ("Liberation Serif", "LiberationSerif-Bold.ttf"),
    ("Liberation Serif", "LiberationSerif-Italic.ttf"),
    ("Liberation Serif", "LiberationSerif-BoldItalic.ttf"),
    ("Liberation Mono", "LiberationMono-Regular.ttf"),
    ("Liberation Mono", "LiberationMono-Bold.ttf"),
    ("Liberation Mono", "LiberationMono-Italic.ttf"),
    ("Liberation Mono", "LiberationMono-BoldItalic.ttf"),
    ("DejaVu Sans", "DejaVuSans.ttf"),
    ("DejaVu Sans", "DejaVuSans-Bold.ttf"),
    ("STIX Two Math", "STIXTwoMath-Regular.ttf"),
    ("Noto Naskh Arabic", "NotoNaskhArabic-Regular.ttf"),
    ("Noto Naskh Arabic", "NotoNaskhArabic-Bold.ttf"),
    ("Noto Sans Arabic", "NotoSansArabic-Regular.ttf"),
    ("Noto Sans Arabic", "NotoSansArabic-Bold.ttf"),
    ("Noto Serif Hebrew", "NotoSerifHebrew-Regular.ttf"),
    ("Noto Serif Hebrew", "NotoSerifHebrew-Bold.ttf"),
    ("Noto Sans Hebrew", "NotoSansHebrew-Regular.ttf"),
    ("Noto Sans Hebrew", "NotoSansHebrew-Bold.ttf"),
];

/// The bundled family that will serve a requested family (for lazy loading hosts).
pub fn bundled_family_for(requested: &str) -> &'static str {
    let lower = requested.trim().to_lowercase();
    if let Some(b) = BUNDLED_FONT_FILES
        .iter()
        .find(|(fam, _)| fam.to_lowercase() == lower)
    {
        return b.0;
    }
    if let Some((_, subs)) = SUBSTITUTES.iter().find(|(name, _)| *name == lower)
        && let Some(s) = subs
            .iter()
            .find(|s| BUNDLED_FONT_FILES.iter().any(|(f, _)| f == *s))
    {
        return BUNDLED_FONT_FILES
            .iter()
            .find(|(f, _)| f == s)
            .map_or(SANS_FALLBACK, |b| b.0);
    }
    if SymbolFont::from_family(&lower).is_some() {
        return "DejaVu Sans";
    }
    SANS_FALLBACK
}

#[cfg(test)]
mod test;
