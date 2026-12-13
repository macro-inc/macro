//! The WebAssembly API used by the browser editor's worker.
//!
//! Structured values cross the boundary as JSON strings (parsed once on the
//! JavaScript side) and pixels as straight-alpha RGBA bytes ready for
//! `ImageData`.

use crate::collab::{CollabChange, Entries, Layout};
use crate::edit::{CellRef, EditOp, Editor, FindOptions};
use crate::font::FontDb;
use crate::model::field::FieldTime;
use crate::model::presentation::Presentation;
use crate::render::Layer;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    /// Fonts shared by every open document (the bundled set plus registered extras).
    static FONTS: RefCell<FontDb> = RefCell::new(bundled_fonts());
}

fn bundled_fonts() -> FontDb {
    let mut db = FontDb::new();
    crate::font::embedded::register_bundled(&mut db);
    db
}

/// The browser's local time, which automatic date fields show.
fn local_now() -> FieldTime {
    let d = js_sys::Date::new_0();
    FieldTime {
        year: d.get_full_year() as i32,
        month: (d.get_month() + 1) as u8,
        day: d.get_date() as u8,
        hour: d.get_hours() as u8,
        minute: d.get_minutes() as u8,
        second: d.get_seconds() as u8,
    }
}

fn js_err(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

fn to_json(v: &impl serde::Serialize) -> Result<String, JsError> {
    serde_json::to_string(v).map_err(js_err)
}

/// The replacements the engine draws a family with when it is not
/// registered, best first (JSON array), so a host can load them on demand.
#[wasm_bindgen(js_name = fontSubstitutes)]
pub fn font_substitutes(family: &str) -> Result<String, JsError> {
    to_json(&crate::font::substitutes_for(family))
}

/// Registers an extra font file (TTF, OTF, TTC, WOFF or WOFF2) for every
/// document; a variable font adds a face per style it can draw.
#[wasm_bindgen(js_name = registerFont)]
pub fn register_font(bytes: Vec<u8>) -> usize {
    FONTS.with(|f| f.borrow_mut().register(bytes).len())
}

/// A preset shape's outline at `w`×`h` points as JSON `[{d, fill, stroke}]`
/// (SVG path data), or `null` for an unknown preset. For shape galleries.
#[wasm_bindgen(js_name = presetPaths)]
pub fn preset_paths(name: &str, w: f64, h: f64) -> Result<String, JsError> {
    to_json(&crate::geometry::preset_svg(name, w, h))
}

/// Renders an equation written in the LaTeX-style linear format as a PNG,
/// for the equation editor's preview and galleries: `size` in points,
/// `scale` pixels per point, `color` as `RRGGBB`; empty slots show as
/// dotted boxes. Fails with what is wrong with the linear text.
#[wasm_bindgen(js_name = renderEquation)]
pub fn render_equation(
    latex: &str,
    display: bool,
    size: f64,
    scale: f64,
    color: &str,
) -> Result<Vec<u8>, JsError> {
    let color = crate::model::color::Rgba::from_hex(color.trim_start_matches('#'))
        .unwrap_or(crate::model::color::Rgba::BLACK);
    let raster = FONTS
        .with(|f| {
            crate::math::preview::render_equation(
                latex,
                display,
                size.clamp(1.0, 400.0) as f32,
                scale.clamp(0.1, 8.0) as f32,
                color,
                &f.borrow(),
            )
        })
        .map_err(js_err)?;
    Ok(raster.to_png())
}

/// The SmartArt layouts, color variations, and styles the galleries list,
/// as JSON `{layouts, colors, styles}`.
#[wasm_bindgen(js_name = smartArtCatalog)]
pub fn smart_art_catalog() -> Result<String, JsError> {
    to_json(&crate::edit::smart_art_catalog())
}

/// A SmartArt gallery preview as JSON `[{d, fill, fillOpacity, stroke,
/// strokeWidth}]` (SVG paths), or `null` for an unknown layout. `spec` is
/// JSON `{layout, colors?, style?, width, height, theme?}`.
#[wasm_bindgen(js_name = smartArtPreview)]
pub fn smart_art_preview(spec: &str) -> Result<String, JsError> {
    let spec: crate::edit::SmartArtPreviewSpec = serde_json::from_str(spec).map_err(js_err)?;
    to_json(&crate::edit::smart_art_preview(&spec))
}

/// An open presentation with undo history.
///
/// Reads that take a slide `index` (outlines, rendering, text layout,
/// copying shapes) also take the id of a slide master or layout (always at
/// least 2147483648) in its place, for Slide Master view.
#[wasm_bindgen]
pub struct PptxDocument {
    editor: Editor,
}

#[wasm_bindgen]
impl PptxDocument {
    /// Opens a `.pptx` file.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: Vec<u8>) -> Result<PptxDocument, JsError> {
        console_error_panic_hook::set_once();
        let mut pres = Presentation::open(bytes).map_err(js_err)?;
        pres.set_clock(Some(local_now()));
        Ok(Self {
            editor: Editor::new(pres),
        })
    }

    /// Opens the presentation that shared collaborative entries describe
    /// (`Entries` JSON). `seed` makes this peer's new names and ids unique.
    #[wasm_bindgen(js_name = fromEntries)]
    pub fn from_entries(entries: &str, seed: f64) -> Result<PptxDocument, JsError> {
        console_error_panic_hook::set_once();
        let entries: Entries = serde_json::from_str(entries).map_err(js_err)?;
        let mut pres = Presentation::from_entries(entries, seed as u64).map_err(js_err)?;
        pres.set_clock(Some(local_now()));
        Ok(Self {
            editor: Editor::new(pres),
        })
    }

    /// Opens the presentation that shared entries describe (`Entries` JSON,
    /// `opcAssets` included) with the bytes of the offloaded binary parts
    /// fetched so far (`Record<partName, Uint8Array>`). Parts not given
    /// (video and audio, failed fetches) stay out until `registerAsset`.
    #[wasm_bindgen(js_name = fromEntriesWithAssets)]
    pub fn from_entries_with_assets(
        entries: &str,
        seed: f64,
        assets: JsValue,
    ) -> Result<PptxDocument, JsError> {
        console_error_panic_hook::set_once();
        let entries: Entries = serde_json::from_str(entries).map_err(js_err)?;
        let mut raw = std::collections::BTreeMap::new();
        if !assets.is_null() && !assets.is_undefined() {
            let object: js_sys::Object = assets
                .dyn_into()
                .map_err(|_| JsError::new("assets must map part names to Uint8Array"))?;
            let pairs = js_sys::Object::entries(&object);
            for i in 0..pairs.length() {
                let pair: js_sys::Array = pairs
                    .get(i)
                    .dyn_into()
                    .map_err(|_| JsError::new("invalid assets entry"))?;
                let part = pair
                    .get(0)
                    .as_string()
                    .ok_or_else(|| JsError::new("an asset's part name must be a string"))?;
                let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
                raw.insert(crate::collab::assets::part_name(&part), bytes);
            }
        }
        let mut pres = Presentation::from_entries_with_raw_assets(entries, seed as u64, &raw)
            .map_err(js_err)?;
        pres.set_clock(Some(local_now()));
        Ok(Self {
            editor: Editor::new(pres),
        })
    }

    /// Hydrates (or replaces) an offloaded binary part with the bytes fetched
    /// for its `opcAssets` descriptor; not reported back as a local change.
    #[wasm_bindgen(js_name = registerAsset)]
    pub fn register_asset(&mut self, part: &str, bytes: Vec<u8>) {
        self.pres().register_asset(part, bytes);
    }

    /// Drops an offloaded binary part whose `opcAssets` entry is gone; not
    /// reported back as a local change.
    #[wasm_bindgen(js_name = removeAsset)]
    pub fn remove_asset(&mut self, part: &str) {
        self.pres().remove_asset(part);
    }

    /// Starts collaborative editing of a file opened with the constructor;
    /// the next `collabChanges` describes the whole presentation, in the
    /// layout `format` names (format 1 when omitted).
    #[wasm_bindgen(js_name = enableCollab)]
    pub fn enable_collab(&mut self, seed: f64, format: Option<u32>) -> Result<(), JsError> {
        let layout = match format {
            None => Layout::default(),
            Some(format) => Layout::from_format(format)
                .ok_or_else(|| JsError::new(&format!("unknown collaborative format {format}")))?,
        };
        self.pres().enable_collab_with(seed as u64, layout);
        Ok(())
    }

    /// Entry changes the shared maps need after local edits since the last
    /// call (JSON `CollabChange[]`: string-map entries, and in format 2
    /// shared-text changes).
    #[wasm_bindgen(js_name = collabChanges)]
    pub fn collab_changes(&mut self) -> Result<String, JsError> {
        let changes = self.pres().collab_changes().map_err(js_err)?;
        to_json(&changes)
    }

    /// Applies entry changes from the shared maps (other peers, undo, redo);
    /// returns the `EditResult` as JSON.
    #[wasm_bindgen(js_name = applyCollab)]
    pub fn apply_collab(&mut self, changes: &str) -> Result<String, JsError> {
        let changes: Vec<CollabChange> = serde_json::from_str(changes).map_err(js_err)?;
        let result = self.pres().apply_collab_changes(&changes).map_err(js_err)?;
        to_json(&result)
    }

    fn pres(&mut self) -> &mut Presentation {
        self.editor.presentation_mut()
    }

    /// Brings the time automatic date fields show up to date (an undo may
    /// have restored an older one).
    fn tick(&mut self) {
        self.pres().set_clock(Some(local_now()));
    }

    /// Number of slides.
    #[wasm_bindgen(js_name = slideCount)]
    pub fn slide_count(&self) -> usize {
        self.editor.presentation().slides().len()
    }

    /// Slide size in points, `[width, height]`.
    #[wasm_bindgen(js_name = slideSize)]
    pub fn slide_size(&self) -> Vec<f64> {
        let (w, h) = self.editor.presentation().slide_size();
        vec![w as f64 / 12_700.0, h as f64 / 12_700.0]
    }

    /// The deck outline as JSON (`DeckOutline`).
    pub fn outline(&mut self) -> Result<String, JsError> {
        let o = FONTS
            .with(|f| self.pres().outline_with_fonts(&f.borrow()))
            .map_err(js_err)?;
        to_json(&o)
    }

    /// One slide's outline as JSON (`SlideOutline`).
    #[wasm_bindgen(js_name = slideOutline)]
    pub fn slide_outline(&mut self, index: usize) -> Result<String, JsError> {
        let o = FONTS
            .with(|f| self.pres().slide_outline_with_fonts(index, &f.borrow()))
            .map_err(js_err)?;
        to_json(&o)
    }

    /// Renders a slide; returns straight-alpha RGBA rows (`width × height × 4` bytes).
    pub fn render(&mut self, index: usize, width: u32) -> Result<Vec<u8>, JsError> {
        self.tick();
        let width = width.clamp(16, 8192);
        let raster = FONTS
            .with(|f| self.pres().render_slide(index, width, &f.borrow()))
            .map_err(js_err)?;
        Ok(raster.to_straight_rgba())
    }

    /// Renders one layer of a slide: `mode` is `"without"` (everything except
    /// the shape) or `"only"` (the shape alone over transparency).
    #[wasm_bindgen(js_name = renderLayer)]
    pub fn render_layer(
        &mut self,
        index: usize,
        width: u32,
        mode: &str,
        shape: u32,
    ) -> Result<Vec<u8>, JsError> {
        let layer = match mode {
            "without" => Layer::Without(shape),
            "only" => Layer::Only(shape),
            other => return Err(JsError::new(&format!("unknown layer mode `{other}`"))),
        };
        self.tick();
        let width = width.clamp(16, 8192);
        let raster = FONTS
            .with(|f| self.pres().render_layer(index, layer, width, &f.borrow()))
            .map_err(js_err)?;
        Ok(raster.to_straight_rgba())
    }

    /// Renders the top-level slide shapes at z-order positions `start..end`
    /// (see `Layer::Span`), over the background and inherited shapes when
    /// `backdrop`.
    #[wasm_bindgen(js_name = renderSpan)]
    pub fn render_span(
        &mut self,
        index: usize,
        width: u32,
        start: usize,
        end: usize,
        backdrop: bool,
    ) -> Result<Vec<u8>, JsError> {
        self.tick();
        let width = width.clamp(16, 8192);
        let layer = Layer::Span {
            start,
            end,
            backdrop,
        };
        let raster = FONTS
            .with(|f| self.pres().render_layer(index, layer, width, &f.borrow()))
            .map_err(js_err)?;
        Ok(raster.to_straight_rgba())
    }

    /// Lays out a shape's text for carets as JSON (`TextLayoutInfo`, or `null`);
    /// with `row` and `col`, the text of that table cell.
    #[wasm_bindgen(js_name = textLayout)]
    pub fn text_layout(
        &mut self,
        index: usize,
        shape: u32,
        row: Option<usize>,
        col: Option<usize>,
    ) -> Result<String, JsError> {
        let cell = match (row, col) {
            (Some(row), Some(col)) => Some(CellRef { row, col }),
            (None, None) => None,
            _ => return Err(JsError::new("give both `row` and `col` for a table cell")),
        };
        let lay = FONTS
            .with(|f| self.pres().text_layout(index, shape, cell, &f.borrow()))
            .map_err(js_err)?;
        to_json(&lay)
    }

    /// A shape's outline as editable paths in shape-local points, with its
    /// shape-local → slide transform, as JSON (`ShapeGeometryInfo`, or
    /// `null` for groups and graphic frames). For Edit Points.
    #[wasm_bindgen(js_name = geometryPaths)]
    pub fn geometry_paths(&mut self, index: usize, shape: u32) -> Result<String, JsError> {
        let info = self.pres().geometry_paths(index, shape).map_err(js_err)?;
        to_json(&info)
    }

    /// The bytes of a video or audio clip (`MediaOutline.part`).
    #[wasm_bindgen(js_name = mediaBytes)]
    pub fn media_bytes(&mut self, part: &str) -> Result<Vec<u8>, JsError> {
        self.pres().media_bytes(part).map_err(js_err)
    }

    /// The bytes of an embedded package, such as a chart's workbook
    /// (`ChartDataSource.workbook`).
    #[wasm_bindgen(js_name = embeddedBytes)]
    pub fn embedded_bytes(&mut self, part: &str) -> Result<Vec<u8>, JsError> {
        self.pres().embedded_bytes(part).map_err(js_err)
    }

    /// A slide's clickable areas as JSON (`LinkRegion[]`): linked text, then
    /// linked shapes.
    #[wasm_bindgen(js_name = linkRegions)]
    pub fn link_regions(&mut self, index: usize) -> Result<String, JsError> {
        let regions = FONTS
            .with(|f| self.pres().link_regions(index, &f.borrow()))
            .map_err(js_err)?;
        to_json(&regions)
    }

    /// Applies a JSON array of edit operations atomically; returns the `EditResult` as JSON.
    ///
    /// Batches with the same `group` merge into one undo step (typing).
    pub fn apply(&mut self, ops: &str, group: Option<String>) -> Result<String, JsError> {
        let ops: Vec<EditOp> = serde_json::from_str(ops).map_err(js_err)?;
        self.tick();
        // Collaborative undo runs on the shared maps, not on local snapshots.
        let result = if self.editor.presentation().is_collaborative() {
            FONTS.with(|f| self.pres().apply(&ops, &f.borrow()))
        } else {
            FONTS.with(|f| self.editor.apply(&ops, group.as_deref(), &f.borrow()))
        }
        .map_err(js_err)?;
        to_json(&result)
    }

    /// Ends the current typing group.
    #[wasm_bindgen(js_name = breakGroup)]
    pub fn break_group(&mut self) {
        self.editor.break_group();
    }

    /// Undoes one step; returns the `EditResult` JSON, or `None` when there is nothing to undo.
    pub fn undo(&mut self) -> Result<Option<String>, JsError> {
        self.editor.undo().map(|r| to_json(&r)).transpose()
    }

    /// Redoes one step.
    pub fn redo(&mut self) -> Result<Option<String>, JsError> {
        self.editor.redo().map(|r| to_json(&r)).transpose()
    }

    /// Whether undo is possible.
    #[wasm_bindgen(js_name = canUndo)]
    pub fn can_undo(&self) -> bool {
        self.editor.can_undo()
    }

    /// Whether redo is possible.
    #[wasm_bindgen(js_name = canRedo)]
    pub fn can_redo(&self) -> bool {
        self.editor.can_redo()
    }

    /// The id of the step undo would revert (absent when there is none).
    #[wasm_bindgen(js_name = undoStep)]
    pub fn undo_step(&self) -> Option<u32> {
        self.editor.undo_step()
    }

    /// The id of the step redo would re-apply (absent when there is none).
    #[wasm_bindgen(js_name = redoStep)]
    pub fn redo_step(&self) -> Option<u32> {
        self.editor.redo_step()
    }

    /// Serializes the current state to `.pptx` bytes.
    pub fn save(&mut self) -> Result<Vec<u8>, JsError> {
        self.editor.save().map_err(js_err)
    }

    /// Font families the document asked for that are not available (JSON
    /// array); families the document embeds are available.
    #[wasm_bindgen(js_name = missingFonts)]
    pub fn missing_fonts(&self) -> Result<String, JsError> {
        FONTS.with(|f| to_json(&self.editor.presentation().missing_fonts(&f.borrow())))
    }

    /// The Latin font families the document's text names, most used first
    /// (JSON array).
    #[wasm_bindgen(js_name = fontFamilies)]
    pub fn font_families(&mut self) -> Result<String, JsError> {
        to_json(&self.pres().font_families())
    }

    /// Every character the document's text uses, each once (a string), so a
    /// host can load just the parts of a font it needs.
    #[wasm_bindgen(js_name = textCharacters)]
    pub fn text_characters(&mut self) -> String {
        self.pres().text_characters()
    }

    /// How each family (JSON array of names) is drawn: JSON array of
    /// `{family, kind: "exact" | "embedded" | "substitute" | "fallback",
    /// drawnWith?}`, where substitutes and fallbacks name the family drawn.
    #[wasm_bindgen(js_name = fontResolution)]
    pub fn font_resolution(&mut self, families: &str) -> Result<String, JsError> {
        let families: Vec<String> = serde_json::from_str(families).map_err(js_err)?;
        let resolved = FONTS.with(|f| self.pres().resolve_fonts(&f.borrow(), &families));
        to_json(&resolved)
    }

    /// The OpenType bytes of the font the document embeds for `family` (its
    /// regular face when it has one), or `undefined` when it embeds no drawn
    /// font for it.
    #[wasm_bindgen(js_name = embeddedFontData)]
    pub fn embedded_font_data(&mut self, family: &str) -> Option<Vec<u8>> {
        self.pres()
            .embedded_font_data(family)
            .map(|data| data.as_ref().clone())
    }

    /// The fonts the document embeds, with whether each is drawn (JSON
    /// array of `{typeface, slot, part, status}`).
    #[wasm_bindgen(js_name = embeddedFonts)]
    pub fn embedded_fonts(&mut self) -> Result<String, JsError> {
        let fonts = self.pres().embedded_fonts().map_err(js_err)?;
        to_json(&*fonts)
    }

    /// Copies shapes of slide `index` (`ids`: JSON array of shape ids) as a
    /// clipboard payload (JSON) for the `pasteShapes` operation.
    #[wasm_bindgen(js_name = copyShapes)]
    pub fn copy_shapes(&mut self, index: usize, ids: &str) -> Result<String, JsError> {
        let ids: Vec<u32> = serde_json::from_str(ids).map_err(js_err)?;
        let payload = self.pres().copy_shapes(index, &ids).map_err(js_err)?;
        to_json(&payload)
    }

    /// Copies slides (`ids`: JSON array of slide ids) with their notes as a
    /// clipboard payload (JSON) for the `pasteSlides` operation.
    #[wasm_bindgen(js_name = copySlides)]
    pub fn copy_slides(&mut self, ids: &str) -> Result<String, JsError> {
        let ids: Vec<u32> = serde_json::from_str(ids).map_err(js_err)?;
        let payload = self.pres().copy_slides(&ids).map_err(js_err)?;
        to_json(&payload)
    }

    /// Finds text in every slide (`options`: `FindOptions` JSON); returns
    /// `TextMatch[]` JSON.
    #[wasm_bindgen(js_name = findText)]
    pub fn find_text(&mut self, query: &str, options: &str) -> Result<String, JsError> {
        let options: FindOptions = if options.trim().is_empty() {
            FindOptions::default()
        } else {
            serde_json::from_str(options).map_err(js_err)?
        };
        let matches = self.pres().find_text(query, options).map_err(js_err)?;
        to_json(&matches)
    }
}
