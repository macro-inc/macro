//! Read-only projection types and projector over a canonical Format 3 PresentationML
//! [`loro::LoroDoc`].

use loro::LoroDoc;
use opc_core::{AssetDescriptor, PartPath};
use pptx_engine::collab::container;
use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::schema::{extract_slide_shapes, find_main_part, live_slides, map_pptx_error};
use crate::types::{ShapeId, SlideId, SlideOrderKey};

/// Read-only projection of a single shape's text body on a slide.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeTextProjection {
    /// Validated shape identifier on the owning slide.
    pub shape_id: ShapeId,
    /// Shape display name (`p:cNvPr/@name`), possibly empty.
    pub name: String,
    /// Ordered plain-text paragraphs currently in the shape's text body.
    pub paragraphs: Vec<String>,
}

/// Read-only projection of a single slide in deck order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideProjection {
    /// Stable slide identifier.
    pub slide_id: SlideId,
    /// Canonical OPC part path of this slide (for example `/ppt/slides/slide1.xml`).
    pub part_path: PartPath,
    /// Fractional ordering key associated with this slide.
    pub order_key: SlideOrderKey,
    /// Ordered shape text bodies present on this slide.
    pub shapes: Vec<ShapeTextProjection>,
}

/// Deterministic read-only projection of an entire PresentationML deck.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckProjection {
    /// Canonical OPC part path of the main presentation part (for example `/ppt/presentation.xml`).
    pub main_part: PartPath,
    /// Live slides in presentation display order.
    pub slides: Vec<SlideProjection>,
    /// Offloaded binary assets sorted deterministically by canonical [`PartPath`].
    pub assets: Vec<(PartPath, AssetDescriptor)>,
}

impl DeckProjection {
    /// Looks up a slide projection by [`SlideId`].
    pub fn slide(&self, slide_id: &SlideId) -> Option<&SlideProjection> {
        self.slides.iter().find(|s| &s.slide_id == slide_id)
    }

    /// Concatenates all non-empty shape text across all slides in presentation order.
    ///
    /// Paragraphs within a shape are joined by `"\n"`, shapes within a slide by `"\n"`,
    /// and non-empty slides by `"\n\n"`.
    pub fn plain_text(&self) -> String {
        let slide_texts: Vec<String> = self
            .slides
            .iter()
            .filter_map(|slide| {
                let shape_texts: Vec<String> = slide
                    .shapes
                    .iter()
                    .map(|shape| shape.paragraphs.join("\n"))
                    .filter(|text| !text.is_empty())
                    .collect();
                if shape_texts.is_empty() {
                    None
                } else {
                    Some(shape_texts.join("\n"))
                }
            })
            .collect();
        slide_texts.join("\n\n")
    }
}

/// Projects a [`DeckProjection`] from the current Format 3 CRDT state in `doc`.
pub fn project_deck(doc: &LoroDoc) -> Result<DeckProjection, SlidesError> {
    let entries = pptx_engine::collab::loro::read_entries(doc).map_err(map_pptx_error)?;
    if !entries.is_seeded() {
        return Err(SlidesError::CorruptState(
            "missing pptxMeta.format in slides room".to_owned(),
        ));
    }

    let main_part = find_main_part(&entries)?;
    let ordered_slides = live_slides(&entries, &main_part)?;

    let mut slides = Vec::with_capacity(ordered_slides.len());
    for slide in ordered_slides {
        let shapes = extract_slide_shapes(&entries, slide.part_path.as_str())?;
        slides.push(SlideProjection {
            slide_id: slide.slide_id,
            part_path: slide.part_path,
            order_key: slide.order_key,
            shapes,
        });
    }

    let mut assets = Vec::new();
    for (key, value) in entries.map(container::OPC_ASSETS) {
        let path = PartPath::parse(key)?;
        let desc: AssetDescriptor = serde_json::from_str(value).map_err(|err| {
            SlidesError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        assets.push((path, desc));
    }
    assets.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));

    Ok(DeckProjection {
        main_part,
        slides,
        assets,
    })
}
