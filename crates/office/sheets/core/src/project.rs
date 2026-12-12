//! Read-only projection types and projector over a SpreadsheetML [`loro::LoroDoc`].

use std::collections::BTreeMap;

use loro::LoroDoc;
use opc_core::{AssetDescriptor, PartPath};
use serde::{Deserialize, Serialize};

use crate::error::SheetsError;
use crate::schema::{
    CELLS_CONTAINER, FIELD_PART_PATH, OPC_ASSETS_CONTAINER, SHEETS_CONTAINER, live_sheet_ids,
    read_main_part, read_map, read_opt_map, read_sheet_cells, read_string,
    resolve_unique_sheet_names,
};
use crate::types::{CellRef, CellValue, SheetId, SheetName};

/// Read-only projection of a single sheet in workbook tab order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetProjection {
    /// Stable sheet identifier.
    pub sheet_id: SheetId,
    /// Validated Excel sheet tab name (deterministically disambiguated on concurrent collisions).
    pub name: SheetName,
    /// Canonical OPC part path of this sheet (for example `/xl/worksheets/sheet1.xml`).
    pub part_path: PartPath,
    /// Non-empty cells in strict ascending `(row, col)` order.
    pub cells: BTreeMap<CellRef, CellValue>,
    /// Inclusive bounding `(top_left, bottom_right)` range across `cells`, or `None` when empty.
    pub used_range: Option<(CellRef, CellRef)>,
}

/// Deterministic read-only projection of an entire SpreadsheetML workbook.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkbookProjection {
    /// Canonical OPC part path of the main workbook part (for example `/xl/workbook.xml`).
    pub main_part: PartPath,
    /// Live sheets in workbook display order.
    pub sheets: Vec<SheetProjection>,
    /// Offloaded binary assets sorted deterministically by canonical [`PartPath`].
    pub assets: Vec<(PartPath, AssetDescriptor)>,
}

impl WorkbookProjection {
    /// Looks up a sheet projection by [`SheetId`].
    pub fn sheet(&self, sheet_id: &SheetId) -> Option<&SheetProjection> {
        self.sheets.iter().find(|s| &s.sheet_id == sheet_id)
    }

    /// Looks up a sheet projection case-insensitively by [`SheetName`].
    pub fn sheet_by_name(&self, name: &SheetName) -> Option<&SheetProjection> {
        self.sheets.iter().find(|s| s.name.eq_excel(name))
    }

    /// Formats a deterministic plain-text representation of the workbook across all sheets
    /// in tab order for search indexing and text previews.
    pub fn plain_text(&self) -> String {
        let mut sheet_blocks = Vec::new();

        for sheet in &self.sheets {
            let mut rows: BTreeMap<u32, Vec<String>> = BTreeMap::new();
            for (cell_ref, value) in &sheet.cells {
                let text = value.display_text();
                if !text.is_empty() {
                    rows.entry(cell_ref.row()).or_default().push(text);
                }
            }

            let mut lines = Vec::with_capacity(rows.len() + 1);
            lines.push(sheet.name.as_str().to_owned());
            for row_cells in rows.into_values() {
                lines.push(row_cells.join("\t"));
            }
            sheet_blocks.push(lines.join("\n"));
        }

        sheet_blocks.join("\n\n")
    }
}

/// Projects a [`WorkbookProjection`] from the current CRDT state in `doc`.
pub fn project_workbook(doc: &LoroDoc) -> Result<WorkbookProjection, SheetsError> {
    let main_part = read_main_part(doc)?;
    let sheets_map = doc.get_map(SHEETS_CONTAINER);
    let cells_root_map = doc.get_map(CELLS_CONTAINER);
    let live_ids = live_sheet_ids(doc)?;
    let resolved_names = resolve_unique_sheet_names(doc, &live_ids)?;

    let mut sheets = Vec::with_capacity(live_ids.len());
    for (sheet_id, name) in live_ids.into_iter().zip(resolved_names) {
        let sheet_entry = read_map(&sheets_map, sheet_id.as_str())?;
        let part_path = PartPath::parse(&read_string(&sheet_entry, FIELD_PART_PATH)?)?;
        let stored_cells =
            read_sheet_cells(read_opt_map(&cells_root_map, sheet_id.as_str()).as_ref())?;

        let mut cells = BTreeMap::new();
        let mut bounds: Option<(u32, u32, u32, u32)> = None;
        for (cell_ref, stored) in stored_cells {
            let col = cell_ref.col();
            let row = cell_ref.row();
            bounds = Some(match bounds {
                None => (col, row, col, row),
                Some((min_c, min_r, max_c, max_r)) => (
                    min_c.min(col),
                    min_r.min(row),
                    max_c.max(col),
                    max_r.max(row),
                ),
            });
            cells.insert(cell_ref, stored.value);
        }

        let used_range = match bounds {
            None => None,
            Some((min_c, min_r, max_c, max_r)) => {
                Some((CellRef::new(min_c, min_r)?, CellRef::new(max_c, max_r)?))
            }
        };

        sheets.push(SheetProjection {
            sheet_id,
            name,
            part_path,
            cells,
            used_range,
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
            SheetsError::CorruptState(format!("invalid asset descriptor for `{key}`: {err}"))
        })?;
        assets.push((path, desc));
    }

    Ok(WorkbookProjection {
        main_part,
        sheets,
        assets,
    })
}
