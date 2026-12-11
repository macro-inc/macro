//! Read-only projection types and projector over a PresentationML [`loro::LoroDoc`].

use loro::LoroDoc;
use opc_core::{AssetDescriptor, PartPath};
use serde::{Deserialize, Serialize};

use crate::error::SlidesError;
use crate::schema::{
    FIELD_NAME, FIELD_ORDER_KEY, FIELD_PARAGRAPHS, FIELD_PART_PATH, FIELD_SHAPE_IDS,
    OPC_ASSETS_CONTAINER, SHAPE_TEXTS_CONTAINER, SLIDES_CONTAINER, live_slide_ids, read_main_part,
    read_map, read_movable_list, read_opt_map, read_paragraphs, read_string,
};
use crate::types::{ShapeId, SlideId, SlideOrderKey};

/// Read-only projection of a single shape's text body on a slide.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeTextProjection {
    /// Validated shape identifier on the owning slide.
    pub shape_id: ShapeId,
    /// Shape display name (`p:cNvPr/@name`), possibly empty.
    pub name: String,
    /// Ordered plain-text paragraphs currently in the shape's [`loro::LoroText`] buffers.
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

/// Projects a [`DeckProjection`] from the current CRDT state in `doc`.
pub fn project_deck(doc: &LoroDoc) -> Result<DeckProjection, SlidesError> {
    let main_part = read_main_part(doc)?;
    let slides_map = doc.get_map(SLIDES_CONTAINER);
    let shape_texts_map = doc.get_map(SHAPE_TEXTS_CONTAINER);
    let live_ids = live_slide_ids(doc)?;

    let mut slides = Vec::with_capacity(live_ids.len());
    for slide_id in live_ids {
        let slide_entry = read_map(&slides_map, slide_id.as_str())?;
        let part_path = PartPath::parse(&read_string(&slide_entry, FIELD_PART_PATH)?)?;
        let order_key = SlideOrderKey::parse(&read_string(&slide_entry, FIELD_ORDER_KEY)?)?;
        let shape_ids_json = read_string(&slide_entry, FIELD_SHAPE_IDS)?;
        let shape_id_strs: Vec<String> = serde_json::from_str(&shape_ids_json)
            .map_err(|err| SlidesError::CorruptState(format!("invalid shape_ids JSON: {err}")))?;

        let slide_shapes_map = read_opt_map(&shape_texts_map, slide_id.as_str());
        let mut shapes = Vec::with_capacity(shape_id_strs.len());
        for raw_shape_id in shape_id_strs {
            let shape_id = ShapeId::parse(&raw_shape_id)?;
            if let Some(ref map) = slide_shapes_map
                && let Some(shape_entry) = read_opt_map(map, shape_id.as_str())
            {
                let name = read_string(&shape_entry, FIELD_NAME)?;
                let para_list = read_movable_list(&shape_entry, FIELD_PARAGRAPHS)?;
                let paragraphs = read_paragraphs(&para_list)?;
                shapes.push(ShapeTextProjection {
                    shape_id,
                    name,
                    paragraphs,
                });
            }
        }

        slides.push(SlideProjection {
            slide_id,
            part_path,
            order_key,
            shapes,
        });
    }

    let assets_map = doc.get_map(OPC_ASSETS_CONTAINER);
    let mut asset_keys: Vec<String> = assets_map.keys().map(|k| k.to_string()).collect();
    asset_keys.sort();

    let mut assets = Vec::with_capacity(asset_keys.len());
    for key in asset_keys {
        let path = PartPath::parse(&key)?;
        let desc_json = read_string(&assets_map, &key)?;
        let desc: AssetDescriptor = serde_json::from_str(&desc_json).map_err(|err| {
            SlidesError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        assets.push((path, desc));
    }

    Ok(DeckProjection {
        main_part,
        slides,
        assets,
    })
}
