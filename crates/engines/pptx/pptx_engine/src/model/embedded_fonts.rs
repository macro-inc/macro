//! Fonts embedded in the presentation (`p:embeddedFontLst`), and the font
//! database each document renders with: the host's fonts plus its own.
//!
//! Embedded fonts belong to their document. They are never registered with
//! the host's shared database, so one deck's embedded "Foo" never changes
//! another deck, and a font licensed only for this document stays in it.

use super::presentation::{PartRef, Presentation};
use super::theme::Theme;
use crate::font::embedding::{self, Embedding, UnwrapError};
use crate::font::{DocumentFace, FontDb, Resolution};
use crate::opc::Relationships;
use crate::xml::{Ns, XmlDoc};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The style slot an embedded font fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FontSlot {
    /// `p:regular`.
    Regular,
    /// `p:bold`.
    Bold,
    /// `p:italic`.
    Italic,
    /// `p:boldItalic`.
    BoldItalic,
}

/// Where notes pages live (slides, layouts and masters come from the slide list).
const NOTES_PARTS: &str = "/ppt/notesSlides/";

const SLOTS: [(&str, FontSlot); 4] = [
    ("regular", FontSlot::Regular),
    ("bold", FontSlot::Bold),
    ("italic", FontSlot::Italic),
    ("boldItalic", FontSlot::BoldItalic),
];

impl FontSlot {
    fn bold(self) -> bool {
        matches!(self, FontSlot::Bold | FontSlot::BoldItalic)
    }

    fn italic(self) -> bool {
        matches!(self, FontSlot::Italic | FontSlot::BoldItalic)
    }
}

/// Whether an embedded font is drawn, and if not, why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum EmbeddedFontStatus {
    /// Drawn; its license allows any use.
    Installable,
    /// Drawn; its license allows viewing and editing this document.
    Editable,
    /// Drawn; its license allows viewing and printing this document (the
    /// specification asks for read-only documents; the engine still draws it
    /// while editing, so the text keeps its look).
    PreviewPrint,
    /// Not drawn: its license forbids embedding.
    Restricted,
    /// Not drawn: the part is missing or is not a font.
    Unreadable,
}

impl EmbeddedFontStatus {
    /// Whether the font is drawn.
    pub fn is_used(self) -> bool {
        matches!(
            self,
            Self::Installable | Self::Editable | Self::PreviewPrint
        )
    }
}

/// One font file the presentation embeds.
#[derive(Clone, Debug, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct EmbeddedFont {
    /// The family the presentation names it by (`p:font@typeface`).
    pub typeface: String,
    /// Its style slot.
    pub slot: FontSlot,
    /// Its part name.
    pub part: String,
    /// Whether it is drawn.
    pub status: EmbeddedFontStatus,
    /// The OpenType bytes, when it is drawn.
    #[serde(skip)]
    pub(crate) data: Option<Arc<Vec<u8>>>,
}

/// How one requested family is drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FontResolution {
    /// The family asked about.
    pub family: String,
    /// How it is drawn.
    #[serde(flatten)]
    pub resolution: Resolution,
}

/// The document's embedded fonts and the database built with them.
#[derive(Clone, Default)]
pub(crate) struct DocumentFonts {
    /// The embedded fonts, read on first use.
    embedded: Option<Arc<Vec<EmbeddedFont>>>,
    /// The overlay database, and the host database revision it was built on.
    overlay: Option<((u64, usize), Arc<FontDb>)>,
    /// What the embedded font list said when last read: each slot's
    /// typeface, slot and part.
    list: Vec<(String, FontSlot, String)>,
}

impl Presentation {
    /// The fonts the presentation embeds, in list order.
    pub fn embedded_fonts(&mut self) -> Result<Arc<Vec<EmbeddedFont>>, crate::Error> {
        if let Some(list) = &self.document_fonts.embedded {
            return Ok(Arc::clone(list));
        }
        let list = Arc::new(self.read_embedded_fonts()?);
        self.document_fonts.embedded = Some(Arc::clone(&list));
        Ok(list)
    }

    fn read_embedded_fonts(&mut self) -> Result<Vec<EmbeddedFont>, crate::Error> {
        let main = self.part(&self.main_part.clone())?;
        let list = font_list(&main.doc, &main.rels);
        self.document_fonts.list.clone_from(&list);
        // Each part is decoded once, however many slots name it.
        let mut decoded: HashMap<String, Decoded> = HashMap::new();
        Ok(list
            .into_iter()
            .map(|(typeface, slot, part)| {
                let (status, data) = decoded
                    .entry(part.clone())
                    .or_insert_with(|| match self.pkg.read(&part) {
                        Ok(bytes) => decode(&bytes, &part),
                        Err(_) => (EmbeddedFontStatus::Unreadable, None),
                    })
                    .clone();
                EmbeddedFont {
                    typeface,
                    slot,
                    part,
                    status,
                    data,
                }
            })
            .collect())
    }

    /// The OpenType bytes of a font the presentation embeds for `family`
    /// and draws (its regular face when it has one), for a host that shows
    /// the family's name in it.
    pub fn embedded_font_data(&mut self, family: &str) -> Option<Arc<Vec<u8>>> {
        let fonts = self.embedded_fonts().ok()?;
        // Compared as the font database compares families.
        let wanted = family.trim().to_lowercase();
        let drawn = || {
            fonts
                .iter()
                .filter(|f| f.status.is_used() && f.typeface.trim().to_lowercase() == wanted)
        };
        drawn()
            .find(|f| f.slot == FontSlot::Regular)
            .or_else(|| drawn().next())
            .and_then(|f| f.data.clone())
    }

    /// The database to lay out and draw this presentation with: `base` when
    /// it embeds no usable fonts, else `base` plus its embedded faces (built
    /// once per revision of `base`). `None` means use `base` as it is.
    pub(crate) fn document_font_db(&mut self, base: &FontDb) -> Option<Arc<FontDb>> {
        // Already this document's database (an entry point calling another),
        // or no fonts at all (outlines measured without fonts stay so).
        if base.is_document_layer() || base.is_empty() {
            return None;
        }
        let revision = base.revision();
        if let Some((built_on, db)) = &self.document_fonts.overlay
            && *built_on == revision
        {
            return Some(Arc::clone(db));
        }
        let faces: Vec<DocumentFace> = self
            .embedded_fonts()
            .ok()?
            .iter()
            .filter_map(|f| {
                Some(DocumentFace {
                    family: f.typeface.clone(),
                    bold: f.slot.bold(),
                    italic: f.slot.italic(),
                    data: Arc::clone(f.data.as_ref()?),
                })
            })
            .collect();
        if faces.is_empty() {
            return None;
        }
        let db = Arc::new(base.with_document_faces(&faces));
        // Keep what the previous database found missing until it is drawn
        // again, less what the host has registered since.
        if let Some((_, previous)) = &self.document_fonts.overlay {
            let still_missing: Vec<String> = previous
                .missing_families()
                .into_iter()
                .filter(|family| !db.has_family(family))
                .collect();
            db.note_missing_all(&still_missing);
        }
        self.document_fonts.overlay = Some((revision, Arc::clone(&db)));
        Some(db)
    }

    /// The parts whose text a presentation shows or inherits, each with the
    /// theme it resolves theme fonts against: the slides of the slide list
    /// with their layouts and masters (each master's theme), then the
    /// presentation part (its default text styles) and the notes pages
    /// (the presentation's theme).
    fn text_parts(&mut self) -> Vec<(PartRef, Arc<Theme>)> {
        let mut parts: Vec<(PartRef, Arc<Theme>)> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for entry in self.slides.clone() {
            let Ok(slide) = self.part(&entry.part) else {
                continue;
            };
            let (layout, master) = self.layout_and_master(&slide);
            let theme = self.theme_for(master.as_ref());
            for part in [Some(slide), layout, master].into_iter().flatten() {
                if seen.insert(part.name.clone()) {
                    parts.push((part, Arc::clone(&theme)));
                }
            }
        }
        let deck_theme = self.theme_for(None);
        // The presentation's default text styles, which runs can inherit.
        if let Ok(main) = self.part(&self.main_part.clone())
            && seen.insert(main.name.clone())
        {
            parts.push((main, Arc::clone(&deck_theme)));
        }
        let notes: Vec<String> = self
            .pkg
            .part_names()
            .filter(|name| name.starts_with(NOTES_PARTS) && name.ends_with(".xml"))
            .map(str::to_owned)
            .collect();
        for name in notes {
            if let Ok(part) = self.part(&name)
                && seen.insert(part.name.clone())
            {
                parts.push((part, Arc::clone(&deck_theme)));
            }
        }
        parts
    }

    /// Every character the presentation's text uses (slides, layouts,
    /// masters, notes), each once, in first-seen order: for hosts that load
    /// only the parts of a font (its script subsets) the text needs.
    pub fn text_characters(&mut self) -> String {
        let mut seen: BTreeSet<char> = BTreeSet::new();
        let mut text = String::new();
        for (part, _) in self.text_parts() {
            let doc = &part.doc;
            for node in doc.descendants(doc.root()) {
                if !doc.is(node, Ns::A, "t") {
                    continue;
                }
                for ch in doc.text(node).chars() {
                    if !ch.is_control() && seen.insert(ch) {
                        text.push(ch);
                    }
                }
            }
        }
        text
    }

    /// The Latin font families the presentation's text names (slides,
    /// layouts, masters, notes, and the theme's heading and body fonts), most
    /// used first, then by name. Theme references (`+mj-lt`) count as the
    /// theme's fonts.
    pub fn font_families(&mut self) -> Vec<String> {
        let parts = self.text_parts();
        let deck_theme = self.theme_for(None);
        let mut counts: Vec<(String, usize)> = Vec::new();
        let mut count = |family: &str| {
            let family = family.trim();
            if family.is_empty() {
                return;
            }
            match counts
                .iter_mut()
                .find(|(f, _)| f.eq_ignore_ascii_case(family))
            {
                Some((_, n)) => *n += 1,
                None => counts.push((family.to_owned(), 1)),
            }
        };
        let mut themes: Vec<Arc<Theme>> = vec![Arc::clone(&deck_theme)];
        for (_, theme) in &parts {
            if !themes.iter().any(|t| Arc::ptr_eq(t, theme)) {
                themes.push(Arc::clone(theme));
            }
        }
        for theme in &themes {
            count(&theme.major.latin);
            count(&theme.minor.latin);
        }
        for (part, theme) in &parts {
            let doc = &part.doc;
            for node in doc.descendants(doc.root()) {
                if !doc.is(node, Ns::A, "latin") {
                    continue;
                }
                if let Some(t) = doc.attr(node, "typeface") {
                    count(theme.resolve_typeface(t));
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        counts.into_iter().map(|(family, _)| family).collect()
    }

    /// How each of `families` is drawn in this presentation with `base`
    /// (its embedded fonts included), in order.
    pub fn resolve_fonts(&mut self, base: &FontDb, families: &[String]) -> Vec<FontResolution> {
        let document = self.document_font_db(base);
        let db = document.as_deref().unwrap_or(base);
        families
            .iter()
            .map(|family| FontResolution {
                family: family.clone(),
                resolution: db.resolve(family),
            })
            .collect()
    }

    /// Families this presentation asked for that resolved to a substitute or
    /// fallback, when drawn with `base` (its embedded families excluded).
    pub fn missing_fonts(&self, base: &FontDb) -> Vec<String> {
        let mut missing = base.missing_families();
        // An overlay built on this host, at any revision: its families are
        // still missing unless the host has registered them since.
        if let Some(((host, _), overlay)) = &self.document_fonts.overlay
            && *host == base.revision().0
        {
            for family in overlay.missing_families() {
                if !base.has_family(&family)
                    && !missing.iter().any(|m| m.eq_ignore_ascii_case(&family))
                {
                    missing.push(family);
                }
            }
        }
        if let Some(embedded) = &self.document_fonts.embedded {
            missing.retain(|m| {
                !embedded
                    .iter()
                    .any(|f| f.status.is_used() && f.typeface.eq_ignore_ascii_case(m))
            });
        }
        missing
    }

    /// Forgets the embedded fonts when the presentation part's list of them
    /// changed (it is re-read on every structural change, which rarely
    /// touches it, and rebuilding the font database empties glyph caches).
    pub(crate) fn note_embedded_font_list(&mut self, doc: &XmlDoc, rels: &Relationships) {
        let list = font_list(doc, rels);
        if list != self.document_fonts.list {
            self.document_fonts = DocumentFonts {
                list,
                ..DocumentFonts::default()
            };
        }
    }

    /// Forgets the embedded fonts when one of their parts is forgotten.
    pub(crate) fn forget_embedded_font_part(&mut self, part: &str) {
        if self.document_fonts.list.iter().any(|(_, _, p)| p == part) {
            self.document_fonts.embedded = None;
            self.document_fonts.overlay = None;
        }
    }
}

/// Each embedded font slot as (typeface, slot, part name), in list order.
fn font_list(doc: &XmlDoc, rels: &Relationships) -> Vec<(String, FontSlot, String)> {
    let Some(list) = doc.child(doc.root(), Ns::P, "embeddedFontLst") else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    for entry in doc.children_named(list, Ns::P, "embeddedFont") {
        let Some(typeface) = doc
            .child(entry, Ns::P, "font")
            .and_then(|f| doc.attr(f, "typeface"))
            .map(str::trim)
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        for (local, slot) in SLOTS {
            if let Some(part) = doc
                .child(entry, Ns::P, local)
                .and_then(|s| doc.attr_ns(s, Ns::R, "id"))
                .and_then(|rid| rels.target_part(rid))
            {
                slots.push((typeface.to_owned(), slot, part));
            }
        }
    }
    slots
}

/// An embedded font part's status, and its OpenType bytes when it is drawn.
type Decoded = (EmbeddedFontStatus, Option<Arc<Vec<u8>>>);

/// The status and OpenType bytes of an embedded font part.
fn decode(bytes: &[u8], part: &str) -> Decoded {
    match embedding::unwrap(bytes, Some(embedding::part_name_key(part))) {
        Ok(sfnt) if !crate::font::has_usable_face(&sfnt) => (EmbeddedFontStatus::Unreadable, None),
        Ok(sfnt) => {
            let status = match embedding::embedding(&sfnt) {
                Embedding::Installable => EmbeddedFontStatus::Installable,
                Embedding::Editable => EmbeddedFontStatus::Editable,
                Embedding::PreviewPrint => EmbeddedFontStatus::PreviewPrint,
                Embedding::Restricted => return (EmbeddedFontStatus::Restricted, None),
            };
            (status, Some(Arc::new(sfnt)))
        }
        Err(UnwrapError::Unrecognized) => (EmbeddedFontStatus::Unreadable, None),
    }
}

#[cfg(test)]
mod test;
