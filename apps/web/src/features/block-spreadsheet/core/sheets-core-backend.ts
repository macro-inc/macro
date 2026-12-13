import type {
  DrawingPoint,
  SheetDrawing,
} from '@macro-inc/spreadsheet/sheet-drawings';
import { validateSpreadsheetSheetName } from '@macro-inc/spreadsheet/spreadsheet-sheet-registry';
import { type LoroDoc, LoroMap } from 'loro-crdt';
import {
  asLoroMap,
  blankWorksheetXml,
  CELLS_CONTAINER,
  coerceUiValueToSheetsCoreValue,
  DRAWING_CONTENT_TYPE,
  DRAWING_NS,
  DRAWING_REL_TYPE,
  DRAWING_REL_TYPE_STRICT,
  EMPTY_CELLS_CANONICAL_HASH,
  findOpcMapKey,
  IMAGE_REL_TYPE,
  IMAGE_REL_TYPE_STRICT,
  isDateFormat,
  isFormulaValue,
  isPercentFormat,
  liveSheetsCoreIds,
  MAX_OOXML_SHEET_ID,
  MIN_OOXML_SHEET_ID,
  normalizeOpcPath,
  OPC_ASSETS_CONTAINER,
  OPC_PARTS_CONTAINER,
  OPC_RELS_CONTAINER,
  parseAssetDescriptorJson,
  parseRelationshipJson,
  parseStoredCellJson,
  partDirectory,
  REL_NS,
  REL_NS_STRICT,
  readBool,
  readNumber,
  readRelsEntries,
  readString,
  relativeOpcTarget,
  relsPartPathFor,
  SHEET_ORDER_CONTAINER,
  SHEETS_CONTAINER,
  SHEETS_META_CONTAINER,
  type SheetsCoreAssetDescriptor,
  type SheetsCoreHydrationCache,
  type SheetsCoreRelationship,
  type SheetsCoreStoredCell,
  stripLeadingSlash,
  WORKSHEET_CONTENT_TYPE,
  WORKSHEET_REL_TYPE,
  WORKSHEET_REL_TYPE_STRICT,
  XDR_NS,
} from './sheets-core-schema';
import {
  appendAnchorToDrawingXml,
  buildOneCellPictureAnchorXml,
  rewriteAnchorPlacement,
  spliceDrawingElementIntoWorksheet,
} from './sheets-core-xml';
import {
  formatCellAddress,
  parseCellAddress,
  type SpreadsheetCellEdits,
  type SpreadsheetLayout,
} from './spreadsheet-document';
import { resolvePath } from './xlsx-parts';

export {
  applySheetsCoreCellDiff,
  readSheetsCoreWorkbook,
} from './sheets-core-hydrate';
export {
  buildSheetsCoreArchive,
  CELLS_CONTAINER,
  coerceUiValueToSheetsCoreValue,
  EMPTY_CELLS_CANONICAL_HASH,
  isFormulaValue,
  isSheetsCoreDoc,
  liveSheetsCoreIds,
  OPC_ASSETS_CONTAINER,
  OPC_PARTS_CONTAINER,
  OPC_RELS_CONTAINER,
  OPC_TYPES_CONTAINER,
  parseAssetDescriptorJson,
  parseStoredCellJson,
  readSheetsCoreAssets,
  resolveUniqueSheetsCoreNames,
  SHEET_ORDER_CONTAINER,
  SHEETS_CONTAINER,
  SHEETS_CORE_SCHEMA_VERSION,
  SHEETS_META_CONTAINER,
  type SheetsCoreAssetDescriptor,
  type SheetsCoreCachedValue,
  type SheetsCoreCellValue,
  type SheetsCoreHydrationCache,
  type SheetsCoreRelationship,
  type SheetsCoreStoredCell,
  storedCellToSpreadsheetCell,
} from './sheets-core-schema';

/**
 * Applies cell edits to `cells[sheetId]`, preserving `style_idx`, deleting
 * cleared cells, and setting `sheetsMeta.formulas_dirty = true` whenever a
 * formula is created, modified, or cleared (so `sheets_core` drops stale
 * `calcChain.xml` on export).
 */
export function writeSheetsCoreCells(
  doc: LoroDoc,
  sheetId: string,
  edits: SpreadsheetCellEdits,
  cache?: SheetsCoreHydrationCache,
  commit = true
): void {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const sheetEntry = asLoroMap(sheetsMap.get(sheetId));
  if (!sheetEntry) {
    throw new Error('This sheet no longer exists.');
  }
  if (!readBool(sheetEntry, 'is_worksheet', true)) {
    throw new Error('Chart sheets and macro sheets cannot be edited directly.');
  }

  const cellsRoot = doc.getMap(CELLS_CONTAINER);
  const sheetCells =
    asLoroMap(cellsRoot.get(sheetId)) ??
    cellsRoot.setContainer(sheetId, new LoroMap());

  let touchedFormula = false;
  let wroteAny = false;

  for (const [address, patch] of Object.entries(edits)) {
    const pos = parseCellAddress(address);
    if (!pos) continue;
    const cellRef = formatCellAddress(pos.row, pos.column);
    const existing = parseStoredCellJson(sheetCells.get(cellRef));
    const oldWasFormula = isFormulaValue(existing?.value);

    if (patch === null || patch.value === '') {
      if (existing !== undefined) {
        sheetCells.delete(cellRef);
        wroteAny = true;
      }
      if (oldWasFormula) touchedFormula = true;
      continue;
    }

    // Style-only patches are no-ops in v1 sheets_core (styles.xml is RawGuard-preserved).
    if (patch.value === undefined) continue;

    const styleIdx =
      existing?.style_idx ??
      cache?.originalStylesBySheet.get(sheetId)?.get(cellRef);
    const styleFormat =
      styleIdx !== undefined && cache
        ? cache.styles.numberFormat(styleIdx)
        : undefined;
    const isTextFormatted = patch.format === 'text' || styleFormat === '@';
    const isPercentFormatted =
      patch.format === 'percent' ||
      (styleFormat !== undefined && isPercentFormat(styleFormat));

    let nextValue = coerceUiValueToSheetsCoreValue(patch.value, {
      isTextFormatted,
      isPercentFormatted,
    });

    // Reverse the +1462 read-side shift for date1904 workbooks so edits and
    // structural shifts round-trip exact Excel 1904 serial dates.
    if (
      cache?.date1904 &&
      styleFormat &&
      isDateFormat(styleFormat) &&
      typeof nextValue === 'object' &&
      'Number' in nextValue
    ) {
      const shifted = nextValue.Number - 1462;
      nextValue = { Number: Object.is(shifted, -0) ? 0 : shifted };
    }

    if (nextValue === 'Empty') {
      if (existing !== undefined) {
        sheetCells.delete(cellRef);
        wroteAny = true;
      }
      if (oldWasFormula) touchedFormula = true;
      continue;
    }

    const stored: SheetsCoreStoredCell = {
      value: nextValue,
      ...(styleIdx !== undefined ? { style_idx: styleIdx } : {}),
    };
    sheetCells.set(cellRef, JSON.stringify(stored));
    wroteAny = true;

    if (oldWasFormula || isFormulaValue(nextValue)) {
      touchedFormula = true;
    }
  }

  if (touchedFormula) {
    doc.getMap(SHEETS_META_CONTAINER).set('formulas_dirty', true);
    wroteAny = true;
  }

  if (commit && wroteAny) {
    doc.commit({ origin: 'sheets-core-edit' });
  }
}

/**
 * Renames an existing sheet in `sheets[sheetId].name` after validating Excel
 * sheet-name rules (1..31 chars, forbidden chars, edge quotes, CI uniqueness).
 */
export function renameSheetsCoreSheet(
  doc: LoroDoc,
  sheetId: string,
  newName: string
): void {
  const validated = validateSpreadsheetSheetName(newName);
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const sheetEntry = asLoroMap(sheetsMap.get(sheetId));
  if (!sheetEntry) {
    throw new Error('This sheet no longer exists.');
  }

  for (const otherId of liveSheetsCoreIds(doc)) {
    if (otherId === sheetId) continue;
    const otherEntry = asLoroMap(sheetsMap.get(otherId));
    const otherName = otherEntry ? readString(otherEntry, 'name') : undefined;
    if (otherName && otherName.toLowerCase() === validated.toLowerCase()) {
      throw new Error(`A sheet named “${validated}” already exists.`);
    }
  }

  sheetEntry.set('name', validated);
  doc.commit({ origin: 'sheets-core-rename' });
}

function deduplicateSheetOrder(doc: LoroDoc): void {
  const order = doc.getMovableList(SHEET_ORDER_CONTAINER);
  const seen = new Set<string>();
  const duplicates: number[] = [];
  for (let i = 0; i < order.length; i++) {
    const val = order.get(i);
    if (typeof val === 'string') {
      if (seen.has(val)) duplicates.push(i);
      else seen.add(val);
    }
  }
  for (let i = duplicates.length - 1; i >= 0; i--) {
    order.delete(duplicates[i], 1);
  }
}

function findRawOrderIndex(doc: LoroDoc, sheetId: string): number {
  const order = doc.getMovableList(SHEET_ORDER_CONTAINER);
  for (let i = 0; i < order.length; i++) {
    if (order.get(i) === sheetId) return i;
  }
  return -1;
}

/** Reorders a sheet in `sheetOrder` using `LoroMovableList.move`. */
export function reorderSheetsCoreSheet(
  doc: LoroDoc,
  sheetId: string,
  toIndex: number
): void {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  if (!asLoroMap(sheetsMap.get(sheetId))) {
    throw new Error('This sheet no longer exists.');
  }
  const liveIds = liveSheetsCoreIds(doc);
  if (toIndex < 0 || toIndex >= liveIds.length) {
    throw new Error('Sheet position is out of bounds.');
  }

  deduplicateSheetOrder(doc);
  const fromRaw = findRawOrderIndex(doc, sheetId);
  const targetId = liveIds[toIndex];
  const toRaw = findRawOrderIndex(doc, targetId);
  if (fromRaw === -1 || toRaw === -1) {
    throw new Error('This sheet no longer exists.');
  }

  if (fromRaw !== toRaw) {
    doc.getMovableList(SHEET_ORDER_CONTAINER).move(fromRaw, toRaw);
    doc.commit({ origin: 'sheets-core-reorder' });
  }
}

function randomIntInclusive(min: number, max: number): number {
  const buf = new Uint32Array(1);
  crypto.getRandomValues(buf);
  return Math.floor((buf[0] / 0x1_0000_0000) * (max - min + 1)) + min;
}

function nextUniqueRelId(entries: LoroMap): string {
  const used = new Set(entries.keys().map((k) => k.toLowerCase()));
  for (;;) {
    const candidate = `rId${randomIntInclusive(1_000_000, 999_999_999)}`;
    if (!used.has(candidate.toLowerCase())) return candidate;
  }
}

function getOrCreateRelsEntries(doc: LoroDoc, relsPartPath: string): LoroMap {
  const relsMap = doc.getMap(OPC_RELS_CONTAINER);
  const existingKey = findOpcMapKey(relsMap, relsPartPath);
  let relsEntry = existingKey ? asLoroMap(relsMap.get(existingKey)) : undefined;
  if (!relsEntry) {
    relsEntry = relsMap.setContainer(relsPartPath, new LoroMap());
  }
  return (
    asLoroMap(relsEntry.get('entries')) ??
    relsEntry.setContainer('entries', new LoroMap())
  );
}

/**
 * Adds a new blank worksheet mirroring `crates/office/sheets/core/src/edit.rs:248-419`:
 * allocates collision-resistant random `sheet_id`, `ooxml_id`, `part_path`, `rel_id`,
 * writes the workbook relationship, populates all 10 `sheets[id]` keys, creates
 * `cells[id]`, and inserts into `sheetOrder`.
 */
export function addSheetsCoreSheet(
  doc: LoroDoc,
  requestedName?: string,
  insertAt?: number,
  commit = true
): string {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const liveIds = liveSheetsCoreIds(doc);
  const existingLowerNames = new Set<string>();
  for (const id of liveIds) {
    const entry = asLoroMap(sheetsMap.get(id));
    const existingName = entry ? readString(entry, 'name') : undefined;
    if (existingName) existingLowerNames.add(existingName.toLowerCase());
  }

  let sheetName: string;
  if (requestedName !== undefined) {
    sheetName = validateSpreadsheetSheetName(requestedName);
    if (existingLowerNames.has(sheetName.toLowerCase())) {
      throw new Error(`A sheet named “${sheetName}” already exists.`);
    }
  } else {
    let n = liveIds.length + 1;
    while (existingLowerNames.has(`sheet${n}`)) n++;
    sheetName = `Sheet${n}`;
  }

  const meta = doc.getMap(SHEETS_META_CONTAINER);
  const mainPart = readString(meta, 'main_part') ?? '/xl/workbook.xml';
  const strictOoxml = readBool(meta, 'strict_ooxml', false);

  const usedOoxmlIds = new Set<number>();
  const usedSheetIds = new Set<string>();
  const usedPartKeys = new Set<string>();

  for (const key of sheetsMap.keys()) {
    usedSheetIds.add(key);
    const entry = asLoroMap(sheetsMap.get(key));
    if (!entry) continue;
    const ooxmlId = readNumber(entry, 'ooxml_id');
    if (ooxmlId !== undefined) {
      usedOoxmlIds.add(ooxmlId);
    }
    const partPath = readString(entry, 'part_path');
    if (partPath) usedPartKeys.add(normalizeOpcPath(partPath));
  }
  const partsMap = doc.getMap(OPC_PARTS_CONTAINER);
  for (const key of partsMap.keys()) {
    usedPartKeys.add(normalizeOpcPath(key));
  }

  let newOoxmlId = randomIntInclusive(MIN_OOXML_SHEET_ID, MAX_OOXML_SHEET_ID);
  while (usedOoxmlIds.has(newOoxmlId)) {
    newOoxmlId = randomIntInclusive(MIN_OOXML_SHEET_ID, MAX_OOXML_SHEET_ID);
  }

  let newSheetId = `s_${crypto.randomUUID().replaceAll('-', '').slice(0, 12)}`;
  while (usedSheetIds.has(newSheetId)) {
    newSheetId = `s_${crypto.randomUUID().replaceAll('-', '').slice(0, 12)}`;
  }

  const wsDir = `${partDirectory(mainPart)}/worksheets`;
  let newPartPath = '';
  for (;;) {
    const candidate = `${wsDir}/sheet_${randomIntInclusive(10_000, 999_999_999)}.xml`;
    if (!usedPartKeys.has(normalizeOpcPath(candidate))) {
      newPartPath = candidate;
      break;
    }
  }

  const wbRelsPath = relsPartPathFor(mainPart);
  const wbRelsEntries = getOrCreateRelsEntries(doc, wbRelsPath);
  const newRelId = nextUniqueRelId(wbRelsEntries);
  const relTarget = relativeOpcTarget(mainPart, newPartPath);
  const newWbRel: SheetsCoreRelationship = {
    id: newRelId,
    rel_type: strictOoxml ? WORKSHEET_REL_TYPE_STRICT : WORKSHEET_REL_TYPE,
    target: { Internal: relTarget },
  };
  wbRelsEntries.set(newRelId, JSON.stringify(newWbRel));

  const blankXml = blankWorksheetXml(strictOoxml);
  const newSheetEntry = sheetsMap.setContainer(newSheetId, new LoroMap());
  newSheetEntry.set('sheet_id', newSheetId);
  newSheetEntry.set('ooxml_id', newOoxmlId);
  newSheetEntry.set('name', sheetName);
  newSheetEntry.set('rel_id', newRelId);
  newSheetEntry.set('part_path', newPartPath);
  newSheetEntry.set('content_type', WORKSHEET_CONTENT_TYPE);
  newSheetEntry.set('state', '');
  newSheetEntry.set('is_worksheet', true);
  newSheetEntry.set('raw_xml', blankXml);
  newSheetEntry.set('canonical_hash', EMPTY_CELLS_CANONICAL_HASH);

  doc.getMap(CELLS_CONTAINER).setContainer(newSheetId, new LoroMap());

  const sheetOrder = doc.getMovableList(SHEET_ORDER_CONTAINER);
  const targetLiveIdx =
    insertAt === undefined
      ? liveIds.length
      : Math.max(0, Math.min(insertAt, liveIds.length));
  const nextLiveId = liveIds[targetLiveIdx];
  const rawInsertIdx =
    nextLiveId !== undefined
      ? (() => {
          const found = findRawOrderIndex(doc, nextLiveId);
          return found >= 0 ? found : sheetOrder.length;
        })()
      : sheetOrder.length;
  sheetOrder.insert(rawInsertIdx, newSheetId);

  if (commit) {
    doc.commit({ origin: 'sheets-core-add-sheet' });
  }
  return newSheetId;
}

/**
 * Deletes a sheet mirroring `crates/office/sheets/core/src/edit.rs:450-550`:
 * refuses deleting the last live sheet, cleans up `sheets`, `cells`, `sheetOrder`,
 * `workbook.xml.rels`, the sheet's own `.rels`, back-references in other `.rels`,
 * and marks `formulas_dirty = true` if the deleted sheet contained formulas.
 */
export function deleteSheetsCoreSheet(doc: LoroDoc, sheetId: string): void {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const sheetEntry = asLoroMap(sheetsMap.get(sheetId));
  if (!sheetEntry) {
    throw new Error('This sheet no longer exists.');
  }

  const liveIds = liveSheetsCoreIds(doc);
  if (liveIds.length <= 1 && liveIds.includes(sheetId)) {
    throw new Error('A workbook must keep at least one sheet.');
  }

  const meta = doc.getMap(SHEETS_META_CONTAINER);
  const mainPart = readString(meta, 'main_part') ?? '/xl/workbook.xml';
  const sheetPath = readString(sheetEntry, 'part_path') ?? '';
  const relId = readString(sheetEntry, 'rel_id') ?? '';

  // Check whether deleted sheet contained formulas so stale calcChain.xml is dropped.
  const cellsRoot = doc.getMap(CELLS_CONTAINER);
  const sheetCells = asLoroMap(cellsRoot.get(sheetId));
  let hadFormulas = false;
  if (sheetCells) {
    for (const key of sheetCells.keys()) {
      const stored = parseStoredCellJson(sheetCells.get(key));
      if (isFormulaValue(stored?.value)) {
        hadFormulas = true;
        break;
      }
    }
  }

  // 1. Remove from sheets, cells, and sheetOrder.
  sheetsMap.delete(sheetId);
  cellsRoot.delete(sheetId);

  const sheetOrder = doc.getMovableList(SHEET_ORDER_CONTAINER);
  for (let i = sheetOrder.length - 1; i >= 0; i--) {
    if (sheetOrder.get(i) === sheetId) {
      sheetOrder.delete(i, 1);
    }
  }

  // 2. Remove relationship from workbook.xml.rels.
  const relsMap = doc.getMap(OPC_RELS_CONTAINER);
  const wbRelsPath = relsPartPathFor(mainPart);
  const wbRelsKey = findOpcMapKey(relsMap, wbRelsPath);
  if (wbRelsKey && relId) {
    const wbRelsEntry = asLoroMap(relsMap.get(wbRelsKey));
    const entries = wbRelsEntry
      ? asLoroMap(wbRelsEntry.get('entries'))
      : undefined;
    entries?.delete(relId);
  }

  // 3. Remove the sheet's own .rels part if present.
  if (sheetPath) {
    const sheetRelsPath = relsPartPathFor(sheetPath);
    const sheetRelsKey = findOpcMapKey(relsMap, sheetRelsPath);
    if (sheetRelsKey) {
      relsMap.delete(sheetRelsKey);
    }

    // 4. Prune any internal back-references to the deleted sheet from other .rels parts.
    const deletedNorm = normalizeOpcPath(sheetPath);
    const wbRelsNorm = normalizeOpcPath(wbRelsPath);
    for (const key of relsMap.keys().sort()) {
      if (normalizeOpcPath(key) === wbRelsNorm) continue;
      const sourcePart = relsSourcePartPath(key);
      if (sourcePart === undefined) continue;
      const relsEntry = asLoroMap(relsMap.get(key));
      if (!relsEntry) continue;
      const entriesMap = asLoroMap(relsEntry.get('entries'));
      if (!entriesMap) continue;
      for (const rel of readRelsEntries(relsEntry)) {
        if (!('Internal' in rel.target)) continue;
        const resolved = `/${resolvePath(stripLeadingSlash(sourcePart), rel.target.Internal)}`;
        if (normalizeOpcPath(resolved) === deletedNorm) {
          entriesMap.delete(rel.id);
        }
      }
    }
  }

  if (hadFormulas) {
    meta.set('formulas_dirty', true);
  }

  doc.commit({ origin: 'sheets-core-delete-sheet' });
}

function relsSourcePartPath(relsPartPath: string): string | undefined {
  const norm = relsPartPath.startsWith('/') ? relsPartPath : `/${relsPartPath}`;
  if (norm.toLowerCase() === '/_rels/.rels') return '/';
  const match = /^(.*)\/_rels\/([^/]+)\.rels$/i.exec(norm);
  if (!match) return undefined;
  return `${match[1]}/${match[2]}`;
}

function extensionForImageMime(contentType: string): string {
  const media = contentType.split(';')[0].trim().toLowerCase();
  if (media === 'image/jpeg' || media === 'image/jpg') return 'jpeg';
  if (media === 'image/gif') return 'gif';
  if (media === 'image/webp') return 'webp';
  if (media === 'image/bmp') return 'bmp';
  return 'png';
}

function nextUniqueDrawingShapeId(drawingXml: string): number {
  const used = new Set<number>();
  const regex = /<[^>\s]*cNvPr\b[^>]*\bid="(\d+)"/g;
  for (const match of drawingXml.matchAll(regex)) {
    const id = Number(match[1]);
    if (Number.isInteger(id)) used.add(id);
  }
  for (;;) {
    const candidate = randomIntInclusive(100, 2_000_000_000);
    if (!used.has(candidate)) return candidate;
  }
}

/**
 * Inserts an uploaded binary image asset into a `sheets_core` worksheet:
 * writes ONLY the `AssetDescriptor` JSON into `opcAssets` (never inline base64),
 * wires the worksheet → drawing → media relationships in `opcRels`, and updates
 * the drawing part in `opcParts` (and `<drawing r:id/>` in `sheets[id].raw_xml`
 * when creating the sheet's first drawing part) so the image renders immediately
 * and survives full-parity server `.xlsx`/`.xlsm` export.
 */
export function insertSheetsCoreImage(
  doc: LoroDoc,
  options: {
    sheetId: string;
    asset: SheetsCoreAssetDescriptor;
    from: DrawingPoint;
    width: number;
    height: number;
    name?: string;
    description?: string;
  }
): string {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const sheetEntry = asLoroMap(sheetsMap.get(options.sheetId));
  if (!sheetEntry) {
    throw new Error('This sheet no longer exists.');
  }
  if (!readBool(sheetEntry, 'is_worksheet', true)) {
    throw new Error('Images can only be inserted into worksheets.');
  }

  const meta = doc.getMap(SHEETS_META_CONTAINER);
  const mainPart = readString(meta, 'main_part') ?? '/xl/workbook.xml';
  const strictOoxml = readBool(meta, 'strict_ooxml', false);
  const sheetPath =
    readString(sheetEntry, 'part_path') ??
    `/xl/worksheets/sheet_${options.sheetId}.xml`;
  const xlDir = partDirectory(mainPart) || '/xl';

  // 1. Reuse existing media part for the same blob_ref if already present,
  // else allocate a content-addressed path (collision-free across concurrent peers).
  const assetsMap = doc.getMap(OPC_ASSETS_CONTAINER);
  let mediaPartPath: string | undefined;
  const usedMediaPaths = new Set<string>();
  for (const key of assetsMap.keys().sort()) {
    usedMediaPaths.add(normalizeOpcPath(key));
    const existing = parseAssetDescriptorJson(assetsMap.get(key));
    if (
      existing &&
      existing.blob_ref === options.asset.blob_ref &&
      normalizeOpcPath(key).startsWith(`${xlDir.toLowerCase()}/media/`)
    ) {
      mediaPartPath = key;
      break;
    }
  }
  if (!mediaPartPath) {
    const ext = extensionForImageMime(options.asset.content_type);
    const hashPrefix = options.asset.sha256.slice(0, 12).toLowerCase();
    const preferred = `${xlDir}/media/image_${hashPrefix}.${ext}`;
    if (!usedMediaPaths.has(normalizeOpcPath(preferred))) {
      mediaPartPath = preferred;
    } else {
      for (;;) {
        const candidate = `${xlDir}/media/image_${hashPrefix}_${randomIntInclusive(10_000, 999_999)}.${ext}`;
        if (!usedMediaPaths.has(normalizeOpcPath(candidate))) {
          mediaPartPath = candidate;
          break;
        }
      }
    }
    assetsMap.set(mediaPartPath, JSON.stringify(options.asset));
  }

  // 2. Find existing drawing part for this sheet, or create one and link it from worksheet XML + sheet .rels.
  const partsMap = doc.getMap(OPC_PARTS_CONTAINER);
  const sheetRelsPath = relsPartPathFor(sheetPath);
  const sheetRelsEntries = getOrCreateRelsEntries(doc, sheetRelsPath);
  let drawingPartPath: string | undefined;

  for (const key of sheetRelsEntries.keys().sort()) {
    const rel = parseRelationshipJson(sheetRelsEntries.get(key));
    if (
      rel &&
      (rel.rel_type === DRAWING_REL_TYPE ||
        rel.rel_type === DRAWING_REL_TYPE_STRICT) &&
      'Internal' in rel.target
    ) {
      const resolved = `/${resolvePath(stripLeadingSlash(sheetPath), rel.target.Internal)}`;
      const existingPartKey = findOpcMapKey(partsMap, resolved);
      if (existingPartKey) {
        drawingPartPath = existingPartKey;
        break;
      }
    }
  }

  if (!drawingPartPath) {
    const usedPartKeys = new Set(partsMap.keys().map(normalizeOpcPath));
    for (;;) {
      const candidate = `${xlDir}/drawings/drawing_${randomIntInclusive(10_000, 999_999_999)}.xml`;
      if (!usedPartKeys.has(normalizeOpcPath(candidate))) {
        drawingPartPath = candidate;
        break;
      }
    }

    const drawingRelId = nextUniqueRelId(sheetRelsEntries);
    const sheetDrawingRel: SheetsCoreRelationship = {
      id: drawingRelId,
      rel_type: strictOoxml ? DRAWING_REL_TYPE_STRICT : DRAWING_REL_TYPE,
      target: { Internal: relativeOpcTarget(sheetPath, drawingPartPath) },
    };
    sheetRelsEntries.set(drawingRelId, JSON.stringify(sheetDrawingRel));

    const currentSheetXml =
      readString(sheetEntry, 'raw_xml') ?? blankWorksheetXml(strictOoxml);
    sheetEntry.set(
      'raw_xml',
      spliceDrawingElementIntoWorksheet(
        currentSheetXml,
        drawingRelId,
        strictOoxml
      )
    );

    const drawingPartEntry = partsMap.setContainer(
      drawingPartPath,
      new LoroMap()
    );
    drawingPartEntry.set(
      'raw',
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="${XDR_NS}" xmlns:a="${DRAWING_NS}" xmlns:r="${strictOoxml ? REL_NS_STRICT : REL_NS}"/>`
    );
    drawingPartEntry.set('content_type', DRAWING_CONTENT_TYPE);
  }

  // 3. Add image relationship to drawing .rels.
  const drawingRelsPath = relsPartPathFor(drawingPartPath);
  const drawingRelsEntries = getOrCreateRelsEntries(doc, drawingRelsPath);
  const imageRelId = nextUniqueRelId(drawingRelsEntries);
  const imageRel: SheetsCoreRelationship = {
    id: imageRelId,
    rel_type: strictOoxml ? IMAGE_REL_TYPE_STRICT : IMAGE_REL_TYPE,
    target: { Internal: relativeOpcTarget(drawingPartPath, mediaPartPath) },
  };
  drawingRelsEntries.set(imageRelId, JSON.stringify(imageRel));

  // 4. Append `<xdr:oneCellAnchor>` to the drawing part XML.
  const drawingPartEntry = asLoroMap(partsMap.get(drawingPartPath));
  if (!drawingPartEntry) {
    throw new Error('Drawing part missing from workbook.');
  }
  const currentDrawingXml = readString(drawingPartEntry, 'raw') ?? '';
  const shapeId = nextUniqueDrawingShapeId(currentDrawingXml);
  const anchorXml = buildOneCellPictureAnchorXml({
    shapeId,
    name: options.name || `Picture ${shapeId}`,
    description: options.description,
    relId: imageRelId,
    from: options.from,
    width: options.width,
    height: options.height,
    strictOoxml,
  });
  drawingPartEntry.set(
    'raw',
    appendAnchorToDrawingXml(currentDrawingXml, anchorXml, strictOoxml)
  );

  doc.commit({ origin: 'sheets-core-insert-image' });
  return mediaPartPath;
}

/**
 * Updates drawing anchors in `opcParts[drawingPartPath].raw` when the user
 * moves, resizes, or deletes an existing drawing on a `sheets_core` sheet.
 */
export function syncSheetsCoreDrawingMutations(
  doc: LoroDoc,
  sheetId: string,
  previousDrawings: readonly SheetDrawing[],
  nextDrawings: readonly SheetDrawing[],
  geometry?: {
    layout?: SpreadsheetLayout;
    rowHeights?: Record<number, number>;
    defaultRowHeightPt?: number;
  }
): boolean {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const sheetEntry = asLoroMap(sheetsMap.get(sheetId));
  if (!sheetEntry) return false;
  const sheetPath = readString(sheetEntry, 'part_path');
  if (!sheetPath) return false;

  const relsMap = doc.getMap(OPC_RELS_CONTAINER);
  const sheetRelsKey = findOpcMapKey(relsMap, relsPartPathFor(sheetPath));
  if (!sheetRelsKey) return false;
  const sheetRelsEntry = asLoroMap(relsMap.get(sheetRelsKey));
  if (!sheetRelsEntry) return false;

  const partsMap = doc.getMap(OPC_PARTS_CONTAINER);
  let drawingPartKey: string | undefined;
  for (const rel of readRelsEntries(sheetRelsEntry)) {
    if (
      (rel.rel_type === DRAWING_REL_TYPE ||
        rel.rel_type === DRAWING_REL_TYPE_STRICT) &&
      'Internal' in rel.target
    ) {
      const resolved = `/${resolvePath(stripLeadingSlash(sheetPath), rel.target.Internal)}`;
      drawingPartKey = findOpcMapKey(partsMap, resolved);
      if (drawingPartKey) break;
    }
  }
  if (!drawingPartKey) return false;

  const drawingPart = asLoroMap(partsMap.get(drawingPartKey));
  const rawXml = drawingPart ? readString(drawingPart, 'raw') : undefined;
  if (!drawingPart || !rawXml) return false;

  // Locate top-level anchor elements in document order (`readSheetDrawings` assigns `drawing-1`, `drawing-2`, ...).
  const anchorRegex =
    /<(?:[A-Za-z_][\w.-]*:)?(?:twoCellAnchor|oneCellAnchor|absoluteAnchor)\b[\s\S]*?<\/(?:[A-Za-z_][\w.-]*:)?(?:twoCellAnchor|oneCellAnchor|absoluteAnchor)>/g;
  const anchors = [...rawXml.matchAll(anchorRegex)];
  if (anchors.length !== previousDrawings.length) return false;

  const nextById = new Map(nextDrawings.map((d) => [d.id, d]));
  let updatedXml = rawXml;
  let changed = false;

  // Apply replacements from back to front to keep offsets valid.
  for (let i = anchors.length - 1; i >= 0; i--) {
    const prev = previousDrawings[i];
    const match = anchors[i];
    const start = match.index;
    if (start === undefined) continue;
    const end = start + match[0].length;
    const next = nextById.get(prev.id);

    if (!next) {
      updatedXml = `${updatedXml.slice(0, start)}${updatedXml.slice(end)}`;
      changed = true;
      continue;
    }

    const placementChanged =
      JSON.stringify(prev.from) !== JSON.stringify(next.from) ||
      JSON.stringify(prev.to) !== JSON.stringify(next.to) ||
      prev.width !== next.width ||
      prev.height !== next.height;
    if (!placementChanged) continue;

    const rewrittenAnchor = rewriteAnchorPlacement(match[0], next, geometry);
    if (rewrittenAnchor !== match[0]) {
      updatedXml = `${updatedXml.slice(0, start)}${rewrittenAnchor}${updatedXml.slice(end)}`;
      changed = true;
    }
  }

  if (!changed) return false;
  drawingPart.set('raw', updatedXml);
  doc.commit({ origin: 'sheets-core-drawing-layout' });
  return true;
}
