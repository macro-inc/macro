import type { WorkbookSheetMetadata } from '@macro-inc/spreadsheet/workbook-metadata';
import type { LoroDoc } from 'loro-crdt';
import {
  asLoroMap,
  blankWorksheetXml,
  buildSheetsCoreArchive,
  CELLS_CONTAINER,
  liveSheetsCoreIds,
  MAIN_NAMESPACES,
  normalizeOpcPath,
  parseStoredCellJson,
  RULE_ELEMENTS,
  readBool,
  readSheetsCoreAssets,
  readString,
  resolveUniqueSheetsCoreNames,
  SHEETS_CONTAINER,
  type SheetsCoreAssetDescriptor,
  type SheetsCoreHydrationCache,
  storedCellToSpreadsheetCell,
  stripLeadingSlash,
  textEncoder,
} from './sheets-core-schema';
import {
  DEFAULT_COLUMN_WIDTH,
  formatCellAddress,
  MAX_COLUMN_WIDTH,
  MIN_COLUMN_WIDTH,
  parseCellAddress,
  SPREADSHEET_COLUMNS,
  SPREADSHEET_MAX_COLUMNS,
  SPREADSHEET_MAX_ROWS,
  SPREADSHEET_ROWS,
  type SpreadsheetCells,
  type SpreadsheetLayout,
} from './spreadsheet-document';
import type { SpreadsheetWorkbookSheet } from './workbook-document';
import type { XlsxArchive } from './xlsx-archive';
import { readCheckboxComplements } from './xlsx-checkboxes';
import {
  drawingImports,
  EMU_PER_PIXEL,
  readSheetDrawings,
} from './xlsx-drawings';
import {
  attributes,
  EXCEL_MAX_ROWS,
  parse,
  parseExcelAddress,
  rangeBounds,
  relationships,
  unescapeText,
} from './xlsx-parts';
import { readSheetPivotTables } from './xlsx-pivots';
import { createSheetRulesReader } from './xlsx-sheet-rules';
import {
  readXlsxStylesheet,
  readXlsxTheme,
  type XlsxStylesheet,
} from './xlsx-stylesheet';
import { readXlsxTables } from './xlsx-tables';

function readWorkbookPrDate1904(
  archive: XlsxArchive,
  workbookPath: string
): boolean {
  const bytes = archive.read(workbookPath);
  if (!bytes) return false;
  let date1904 = false;
  try {
    parse(bytes, workbookPath, (parser) => {
      parser.on('opentag', (node) => {
        if (node.local === 'workbookPr') {
          const val = attributes(node);
          date1904 = val.date1904 === '1' || val.date1904 === 'true';
        }
      });
    });
  } catch {
    return false;
  }
  return date1904;
}

function readSheetNotes(
  archive: XlsxArchive,
  sheetPath: string
): Record<string, string> | undefined {
  const notes: Record<string, string> = {};
  const relations = [...relationships(archive, sheetPath).values()].filter(
    (rel) => !rel.external
  );
  for (const rel of relations) {
    if (rel.type !== 'comments') continue;
    const bytes = archive.read(rel.target);
    if (!bytes) continue;
    let ref: string | undefined;
    let note = '';
    let inText = false;
    let inPhonetic = false;
    try {
      parse(bytes, rel.target, (parser) => {
        parser.on('opentag', (node) => {
          if (node.local === 'comment') {
            ref = attributes(node).ref;
            note = '';
          } else if (node.local === 'text') inText = true;
          else if (node.local === 'rPh') inPhonetic = true;
        });
        parser.on('text', (chunk) => {
          if (inText && !inPhonetic && ref !== undefined) note += chunk;
        });
        parser.on('closetag', (node) => {
          if (node.local === 'rPh') inPhonetic = false;
          else if (node.local === 'text') inText = false;
          else if (node.local === 'comment') {
            const text = unescapeText(note).replace(/\r\n?/g, '\n').trim();
            const pos = ref ? parseCellAddress(ref) : undefined;
            if (pos && pos.row < SPREADSHEET_MAX_ROWS && text) {
              notes[formatCellAddress(pos.row, pos.column)] = text;
            }
            ref = undefined;
          }
        });
      });
    } catch {
      // Skip malformed legacy comment parts without failing sheet hydration.
    }
  }
  return Object.keys(notes).length ? notes : undefined;
}

/**
 * Hydrates a single `sheets_core` worksheet from its `raw_xml` (for styles,
 * column widths, row heights, merges, rules, drawings) overlaid with the live
 * `cells[sheetId]` CRDT map.
 */
function hydrateWorksheet(options: {
  doc: LoroDoc;
  archive: XlsxArchive;
  sheetId: string;
  sheetName: string;
  sheetPath: string;
  rawXml: string;
  hidden: boolean;
  styles: XlsxStylesheet;
  theme: (string | undefined)[];
  date1904: boolean;
  assetsByPartPath: Map<string, SheetsCoreAssetDescriptor>;
  importedTables: ReturnType<typeof readXlsxTables>;
  warnings: Set<string>;
}): {
  sheet: SpreadsheetWorkbookSheet;
  originalStyles: Map<string, number>;
} {
  const {
    doc,
    archive,
    sheetId,
    sheetName,
    sheetPath,
    rawXml,
    hidden,
    styles,
    theme,
    date1904,
    assetsByPartPath,
    importedTables,
    warnings,
  } = options;

  const metadata: WorkbookSheetMetadata = {};
  const rowHeights: Record<number, number> = {};
  const hiddenRows: number[] = [];
  const columns: {
    min: number;
    max: number;
    width?: number;
    hidden: boolean;
  }[] = [];
  const merges: string[] = [];
  const originalStyles = new Map<string, number>();

  let defaultWidth = 64;
  let defaultHeight = 15;
  let rowIndex = -1;
  let columnIndex = -1;
  let inSheetData = false;

  const rules = createSheetRulesReader({
    styles,
    warnings,
    formula: (source) => source,
  });

  const rawBytes = textEncoder.encode(rawXml);
  try {
    parse(rawBytes, sheetPath, (parser) => {
      parser.on('opentag', (node) => {
        if (
          RULE_ELEMENTS.has(node.local) &&
          rules.open(node.local, node.uri, attributes(node))
        ) {
          return;
        }
        if (!MAIN_NAMESPACES.has(node.uri)) return;
        const val = attributes(node);
        switch (node.local) {
          case 'sheetData':
            inSheetData = true;
            return;
          case 'sheetFormatPr': {
            const w = Number(val.defaultColWidth);
            if (Number.isFinite(w) && w > 0) {
              defaultWidth = Math.round(w * 7 + 5);
            }
            const h = Number(val.defaultRowHeight);
            if (Number.isFinite(h) && h > 0) defaultHeight = h;
            return;
          }
          case 'sheetView':
            if (val.showGridLines === '0' || val.showGridLines === 'false') {
              metadata.gridlines = false;
            }
            return;
          case 'pane':
            if (val.state === 'frozen' || val.state === 'frozenSplit') {
              const rows = Math.min(
                SPREADSHEET_MAX_ROWS,
                Math.max(0, Math.round(Number(val.ySplit ?? 0)))
              );
              const cols = Math.min(
                SPREADSHEET_MAX_COLUMNS,
                Math.max(0, Math.round(Number(val.xSplit ?? 0)))
              );
              if (
                (rows || cols) &&
                Number.isFinite(rows) &&
                Number.isFinite(cols)
              ) {
                metadata.freeze = { rows, columns: cols };
              }
            }
            return;
          case 'tabColor':
            if (/^[0-9a-f]{8}$/i.test(val.rgb ?? '')) {
              metadata.tabColor = `#${val.rgb.slice(2).toUpperCase()}`;
            }
            return;
          case 'col': {
            const min = Number(val.min);
            const max = Number(val.max);
            if (
              Number.isInteger(min) &&
              Number.isInteger(max) &&
              min >= 1 &&
              min <= max &&
              max <= SPREADSHEET_MAX_COLUMNS
            ) {
              const width = Number(val.width);
              columns.push({
                min: min - 1,
                max: max - 1,
                width: Number.isFinite(width) && width >= 0 ? width : undefined,
                hidden: val.hidden === '1' || val.hidden === 'true',
              });
            }
            return;
          }
          case 'row': {
            const row = val.r === undefined ? rowIndex + 1 : Number(val.r) - 1;
            if (Number.isInteger(row) && row >= 0 && row < EXCEL_MAX_ROWS) {
              rowIndex = row;
              columnIndex = -1;
              const isHidden = val.hidden === '1' || val.hidden === 'true';
              const ht = Number(val.ht);
              const customHt =
                (val.customHeight === '1' || val.customHeight === 'true') &&
                Number.isFinite(ht) &&
                ht >= 0 &&
                ht <= 409.5
                  ? ht
                  : undefined;
              if (row < SPREADSHEET_MAX_ROWS) {
                if (isHidden) hiddenRows.push(row);
                if (customHt !== undefined) rowHeights[row] = customHt;
              }
            }
            return;
          }
          case 'c': {
            if (!inSheetData) return;
            let row = rowIndex;
            let column = columnIndex + 1;
            if (val.r) {
              const pos = parseExcelAddress(val.r);
              if (!pos) return;
              ({ row, column } = pos);
            }
            if (row < 0) row = 0;
            rowIndex = row;
            columnIndex = column;
            if (
              row < SPREADSHEET_MAX_ROWS &&
              column < SPREADSHEET_MAX_COLUMNS
            ) {
              const styleIdx = Number(val.s ?? 0) || 0;
              if (styleIdx > 0) {
                originalStyles.set(formatCellAddress(row, column), styleIdx);
              }
            }
            return;
          }
          case 'mergeCell': {
            const range = rangeBounds(val.ref ?? '');
            if (!range || range.top >= SPREADSHEET_MAX_ROWS) return;
            const bottom = Math.min(range.bottom, SPREADSHEET_MAX_ROWS - 1);
            if (range.top === bottom && range.left === range.right) return;
            merges.push(
              `${formatCellAddress(range.top, range.left)}:${formatCellAddress(bottom, range.right)}`
            );
            return;
          }
          case 'autoFilter': {
            const range = rangeBounds(val.ref ?? '');
            if (range && range.bottom < SPREADSHEET_MAX_ROWS) {
              metadata.autoFilter = `${formatCellAddress(range.top, range.left)}:${formatCellAddress(range.bottom, range.right)}`;
            }
            return;
          }
        }
      });
      parser.on('text', (chunk) => {
        rules.text(chunk);
      });
      parser.on('closetag', (node) => {
        if (RULE_ELEMENTS.has(node.local)) rules.close(node.local, node.uri);
        if (MAIN_NAMESPACES.has(node.uri) && node.local === 'sheetData') {
          inSheetData = false;
        }
      });
    });
  } catch {
    // Keep going with live CRDT cells even if an exotic worksheet XML fragment fails layout parsing.
  }

  const cells: SpreadsheetCells = {};
  let maxRow = -1;
  let maxColumn = -1;

  // Preserve visual styling of originally styled-empty cells from raw_xml.
  for (const [address, styleIdx] of originalStyles) {
    const style = styles.cellStyle(styleIdx);
    if (Object.keys(style).length) {
      cells[address] = { value: '', ...style };
      const pos = parseCellAddress(address);
      if (pos) {
        maxRow = Math.max(maxRow, pos.row);
        maxColumn = Math.max(maxColumn, pos.column);
      }
    }
  }

  // Overlay live cells from `cells[sheetId]`.
  const cellsRoot = doc.getMap(CELLS_CONTAINER);
  const sheetCellsMap = asLoroMap(cellsRoot.get(sheetId));
  if (sheetCellsMap) {
    for (const key of sheetCellsMap.keys()) {
      const pos = parseCellAddress(key);
      if (
        !pos ||
        pos.row >= SPREADSHEET_MAX_ROWS ||
        pos.column >= SPREADSHEET_MAX_COLUMNS
      ) {
        continue;
      }
      const stored = parseStoredCellJson(sheetCellsMap.get(key));
      if (!stored) continue;
      const cell = storedCellToSpreadsheetCell(stored, styles, date1904);
      const canonicalAddr = formatCellAddress(pos.row, pos.column);
      if (cell) {
        cells[canonicalAddr] = cell;
        maxRow = Math.max(maxRow, pos.row);
        maxColumn = Math.max(maxColumn, pos.column);
      } else {
        delete cells[canonicalAddr];
      }
    }
  }

  let rowCount = Math.max(SPREADSHEET_ROWS, maxRow + 1);
  let columnCount = Math.max(SPREADSHEET_COLUMNS, maxColumn + 1);
  for (const merge of merges) {
    const range = rangeBounds(merge);
    if (range) {
      rowCount = Math.max(rowCount, range.bottom + 1);
      columnCount = Math.max(columnCount, range.right + 1);
    }
  }
  rowCount = Math.min(rowCount, SPREADSHEET_MAX_ROWS);
  columnCount = Math.min(columnCount, SPREADSHEET_MAX_COLUMNS);

  const columnWidths: Record<number, number> = {};
  const hiddenColumns: number[] = [];
  for (let col = 0; col < columnCount; col++) {
    const def = columns.findLast((item) => col >= item.min && col <= item.max);
    const px = Math.max(
      MIN_COLUMN_WIDTH,
      Math.min(
        MAX_COLUMN_WIDTH,
        def?.width !== undefined
          ? Math.round(def.width < 1 ? def.width * 12 : def.width * 7 + 5)
          : defaultWidth
      )
    );
    if (px !== DEFAULT_COLUMN_WIDTH) columnWidths[col] = px;
    if (def?.hidden) hiddenColumns.push(col);
  }
  if (hiddenColumns.length >= columnCount) hiddenColumns.length = 0;

  if (merges.length) metadata.merges = merges;
  const { conditionalFormats, validations } = rules.finish();
  if (conditionalFormats.length) {
    metadata.conditionalFormats = conditionalFormats;
  }
  if (validations.length) metadata.validations = validations;
  const notes = readSheetNotes(archive, sheetPath);
  if (notes) metadata.notes = notes;

  const columnWidth = (col: number) =>
    columnWidths[col] ?? DEFAULT_COLUMN_WIDTH;
  const rowHeight = (row: number) => (rowHeights[row] ?? defaultHeight) / 0.75;

  const drawings = readSheetDrawings({
    archive,
    sheetPath,
    theme,
    warnings,
    state: drawingImports(),
    resolveImage: (partPath) =>
      assetsByPartPath.get(normalizeOpcPath(partPath))?.blob_ref,
    locate: (x, y) => {
      let col = 0;
      while (x >= columnWidth(col) && col < SPREADSHEET_MAX_COLUMNS - 1) {
        x -= columnWidth(col++);
      }
      let row = 0;
      while (y >= rowHeight(row) && row < SPREADSHEET_MAX_ROWS - 1) {
        y -= rowHeight(row++);
      }
      return { row, column: col, x: Math.round(x), y: Math.round(y) };
    },
    extent: ({ from, to, width = 0, height = 0 }) => {
      if (!to) return { cx: width * EMU_PER_PIXEL, cy: height * EMU_PER_PIXEL };
      let horizontal = to.x - from.x;
      for (let col = from.column; col < to.column; col++) {
        horizontal += columnWidth(col);
      }
      let vertical = to.y - from.y;
      for (let row = from.row; row < to.row; row++) {
        vertical += rowHeight(row);
      }
      return {
        cx: Math.max(0, horizontal) * EMU_PER_PIXEL,
        cy: Math.max(0, vertical) * EMU_PER_PIXEL,
      };
    },
  });
  if (drawings.length) metadata.drawings = drawings;

  const pivotTables = readSheetPivotTables({
    archive,
    sheetPath,
    sheetName,
    tables: importedTables.map(({ layout }) => layout),
    customFormat: styles.customFormat,
    differential: styles.differentialStyle,
    warnings,
  });
  if (pivotTables.length) metadata.pivotTables = pivotTables;

  const sheetTables = importedTables.flatMap(({ layout, table }) =>
    table && layout.sheet === sheetName ? [table] : []
  );
  if (sheetTables.length) metadata.tables = sheetTables;

  if (hiddenRows.length && hiddenRows.length < rowCount) {
    metadata.hiddenRows = hiddenRows.filter((row) => row < rowCount);
  }
  if (hiddenColumns.length) metadata.hiddenColumns = hiddenColumns;

  const heights = Object.entries(rowHeights).filter(
    ([, h]) => Math.abs(h - defaultHeight) > 0.01
  );
  if (heights.length) metadata.rowHeights = Object.fromEntries(heights);
  if (hidden) metadata.hidden = true;
  if (styles.defaultFont) metadata.defaultFont = styles.defaultFont;

  const layout: SpreadsheetLayout = { rowCount, columnCount, columnWidths };
  return {
    sheet: {
      id: sheetId,
      name: sheetName,
      cells,
      layout,
      ...(Object.keys(metadata).length ? { metadata } : {}),
    },
    originalStyles,
  };
}

/**
 * Hydrates a full `sheets_core` `LoroDoc` into `SpreadsheetWorkbookSheet[]`
 * plus a reusable `SheetsCoreHydrationCache` for fast incremental updates.
 */
export function readSheetsCoreWorkbook(doc: LoroDoc): {
  sheets: SpreadsheetWorkbookSheet[];
  cache: SheetsCoreHydrationCache;
} {
  const warnings = new Set<string>();
  const { archive, mainPart } = buildSheetsCoreArchive(doc);
  const wbRels = relationships(archive, mainPart);
  const stylesPath = [...wbRels.values()].find(
    (item) => item.type === 'styles' && !item.external
  )?.target;
  const themePath = [...wbRels.values()].find(
    (item) => item.type === 'theme' && !item.external
  )?.target;
  const checkboxPath = [...wbRels.values()].find(
    (item) => item.type === 'FeaturePropertyBag' && !item.external
  )?.target;

  const themeBytes = themePath ? archive.read(themePath) : undefined;
  const theme = readXlsxTheme(
    themePath && themeBytes ? { [themePath]: themeBytes } : {},
    themePath
  );
  const stylesBytes = stylesPath ? archive.read(stylesPath) : undefined;
  const checkboxBytes = checkboxPath ? archive.read(checkboxPath) : undefined;
  const styles = readXlsxStylesheet(
    stylesBytes ? new TextDecoder().decode(stylesBytes) : '',
    theme,
    warnings,
    checkboxPath && checkboxBytes
      ? readCheckboxComplements(checkboxBytes, checkboxPath)
      : new Set()
  );
  const date1904 = readWorkbookPrDate1904(archive, mainPart);
  const { byPartPath, byBlobRef } = readSheetsCoreAssets(doc);

  const liveIds = liveSheetsCoreIds(doc);
  const resolvedNames = resolveUniqueSheetsCoreNames(doc, liveIds);
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);

  const worksheetEntries: {
    id: string;
    name: string;
    path: string;
    rawXml: string;
    hidden: boolean;
    isWorksheet: boolean;
  }[] = [];

  for (let i = 0; i < liveIds.length; i++) {
    const id = liveIds[i];
    const entry = asLoroMap(sheetsMap.get(id));
    if (!entry) continue;
    const partPath = stripLeadingSlash(
      readString(entry, 'part_path') ?? `xl/worksheets/sheet_${id}.xml`
    );
    const rawXml = readString(entry, 'raw_xml') ?? blankWorksheetXml(false);
    const state = readString(entry, 'state') ?? '';
    const isWorksheet = readBool(entry, 'is_worksheet', true);
    worksheetEntries.push({
      id,
      name: resolvedNames[i],
      path: partPath,
      rawXml,
      hidden: state === 'hidden' || state === 'veryHidden',
      isWorksheet,
    });
  }

  const importedTables = readXlsxTables(
    archive,
    worksheetEntries
      .filter((entry) => entry.isWorksheet)
      .map((entry) => ({ name: entry.name, path: entry.path })),
    warnings
  );

  const originalStylesBySheet = new Map<string, Map<string, number>>();
  const sheets: SpreadsheetWorkbookSheet[] = [];

  for (const entry of worksheetEntries) {
    if (!entry.isWorksheet) {
      sheets.push({
        id: entry.id,
        name: entry.name,
        cells: {},
        layout: {
          rowCount: SPREADSHEET_ROWS,
          columnCount: SPREADSHEET_COLUMNS,
          columnWidths: {},
        },
        ...(entry.hidden ? { metadata: { hidden: true } } : {}),
      });
      continue;
    }

    const hydrated = hydrateWorksheet({
      doc,
      archive,
      sheetId: entry.id,
      sheetName: entry.name,
      sheetPath: entry.path,
      rawXml: entry.rawXml,
      hidden: entry.hidden,
      styles,
      theme,
      date1904,
      assetsByPartPath: byPartPath,
      importedTables,
      warnings,
    });
    sheets.push(hydrated.sheet);
    originalStylesBySheet.set(entry.id, hydrated.originalStyles);
  }

  // Fallback for an empty workbook (e.g. before initial sheet exists).
  if (!sheets.length) {
    sheets.push({
      id: '1',
      name: 'Sheet1',
      cells: {},
      layout: {
        rowCount: SPREADSHEET_ROWS,
        columnCount: SPREADSHEET_COLUMNS,
        columnWidths: {},
      },
    });
  }

  return {
    sheets,
    cache: {
      styles,
      theme,
      date1904,
      assetsByPartPath: byPartPath,
      assetsByBlobRef: byBlobRef,
      originalStylesBySheet,
    },
  };
}

/**
 * Applies a single cell update from a depth-2 `['cells', sheetId]` Loro diff
 * directly to an in-memory sheet. Returns `true` when the sheet changed.
 */
export function applySheetsCoreCellDiff(
  cache: SheetsCoreHydrationCache,
  sheet: SpreadsheetWorkbookSheet,
  cellRef: string,
  rawJson: unknown
): boolean {
  const pos = parseCellAddress(cellRef);
  if (
    !pos ||
    pos.row >= SPREADSHEET_MAX_ROWS ||
    pos.column >= SPREADSHEET_MAX_COLUMNS
  ) {
    return false;
  }
  const canonicalAddr = formatCellAddress(pos.row, pos.column);

  if (rawJson === undefined || rawJson === null) {
    const origStyleIdx = cache.originalStylesBySheet
      .get(sheet.id)
      ?.get(canonicalAddr);
    if (origStyleIdx !== undefined) {
      const style = cache.styles.cellStyle(origStyleIdx);
      if (Object.keys(style).length) {
        sheet.cells[canonicalAddr] = { value: '', ...style };
        return true;
      }
    }
    if (canonicalAddr in sheet.cells) {
      delete sheet.cells[canonicalAddr];
      return true;
    }
    return false;
  }

  const stored = parseStoredCellJson(rawJson);
  if (!stored) return false;
  const nextCell = storedCellToSpreadsheetCell(
    stored,
    cache.styles,
    cache.date1904
  );
  if (nextCell) {
    sheet.cells[canonicalAddr] = nextCell;
    return true;
  }
  if (canonicalAddr in sheet.cells) {
    delete sheet.cells[canonicalAddr];
    return true;
  }
  return false;
}
