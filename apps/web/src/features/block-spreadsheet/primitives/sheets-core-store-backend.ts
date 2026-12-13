import { fireAndForget } from '@core/util/fireAndForget';
import {
  createOfficeAssetObjectUrl,
  isSafeInlineRasterImageType,
  type OfficeAssetObjectUrl,
} from '@queries/storage/office-runtime';
import { type LoroDoc, type LoroEvent, LoroMap, UndoManager } from 'loro-crdt';
import {
  addSheetsCoreSheet,
  applySheetsCoreCellDiff,
  CELLS_CONTAINER,
  deleteSheetsCoreSheet,
  insertSheetsCoreImage,
  isFormulaValue,
  liveSheetsCoreIds,
  OPC_ASSETS_CONTAINER,
  OPC_PARTS_CONTAINER,
  OPC_RELS_CONTAINER,
  parseStoredCellJson,
  readSheetsCoreAssets,
  readSheetsCoreWorkbook,
  renameSheetsCoreSheet,
  reorderSheetsCoreSheet,
  resolveUniqueSheetsCoreNames,
  SHEET_ORDER_CONTAINER,
  SHEETS_CONTAINER,
  SHEETS_META_CONTAINER,
  type SheetsCoreHydrationCache,
  syncSheetsCoreDrawingMutations,
  writeSheetsCoreCells,
} from '../core/sheets-core-backend';
import {
  parseCellAddress,
  SPREADSHEET_MAX_COLUMNS,
  SPREADSHEET_MAX_ROWS,
  type SpreadsheetCellEdits,
} from '../core/spreadsheet-document';
import type {
  SpreadsheetChanges,
  SpreadsheetStorageBackend,
} from './spreadsheet-storage-backend';

type SheetsCorePendingChanges = {
  full: boolean;
  cells: Map<string, Map<string, unknown>>;
  sheetRenames: Map<string, string>;
  assets: boolean;
};

const nothingSheetsCorePending = (): SheetsCorePendingChanges => ({
  full: false,
  cells: new Map(),
  sheetRenames: new Map(),
  assets: false,
});

function recordSheetsCoreCellsEvent(
  event: LoroEvent,
  pending: SheetsCorePendingChanges
): void {
  if (
    event.path.length !== 2 ||
    typeof event.path[1] !== 'string' ||
    event.diff.type !== 'map'
  ) {
    pending.full = true;
    return;
  }
  const sheetId = event.path[1];
  let entries = pending.cells.get(sheetId);
  if (!entries) {
    entries = new Map();
    pending.cells.set(sheetId, entries);
  }
  for (const [key, value] of Object.entries(event.diff.updated)) {
    entries.set(key, value);
  }
}

function recordSheetsCoreEvent(
  event: LoroEvent,
  pending: SheetsCorePendingChanges,
  failedAssets: Set<string>
): void {
  const root = event.path[0];
  if (root === CELLS_CONTAINER) {
    recordSheetsCoreCellsEvent(event, pending);
    return;
  }
  if (root === SHEETS_CONTAINER) {
    if (
      event.path.length === 2 &&
      typeof event.path[1] === 'string' &&
      event.diff.type === 'map'
    ) {
      const keys = Object.keys(event.diff.updated);
      const nextName = event.diff.updated.name;
      if (
        keys.length === 1 &&
        keys[0] === 'name' &&
        typeof nextName === 'string'
      ) {
        pending.sheetRenames.set(event.path[1], nextName);
        return;
      }
    }
    pending.full = true;
    return;
  }
  if (
    root === SHEET_ORDER_CONTAINER ||
    root === OPC_PARTS_CONTAINER ||
    root === OPC_RELS_CONTAINER
  ) {
    pending.full = true;
    return;
  }
  if (root === OPC_ASSETS_CONTAINER) {
    failedAssets.clear();
    pending.assets = true;
    pending.full = true;
    return;
  }
  if (root === SHEETS_META_CONTAINER && event.diff.type === 'map') {
    const keys = Object.keys(event.diff.updated);
    if (keys.length === 1 && keys[0] === 'formulas_dirty') return;
    pending.full = true;
  }
}

/** Truncates to at most `maxUtf16Len` UTF-16 code units without splitting surrogate pairs. */
function sliceUtf16Safe(value: string, maxUtf16Len: number): string {
  let out = '';
  for (const ch of value) {
    if (out.length + ch.length > maxUtf16Len) break;
    out += ch;
  }
  return out.trimEnd();
}

function applySheetsCoreRenames<T extends { id: string; name: string }>(
  doc: LoroDoc,
  renames: Map<string, string>,
  sheets: Map<string, T>,
  touched: Set<string>
): void {
  if (!renames.size) return;
  for (const [sheetId, nextName] of renames) {
    const current = sheets.get(sheetId);
    if (current && current.name !== nextName) {
      sheets.set(sheetId, { ...current, name: nextName });
      touched.add(sheetId);
    }
  }
  const seenLower = new Set<string>();
  let hasCollision = false;
  for (const sheet of sheets.values()) {
    const lower = sheet.name.toLowerCase();
    if (seenLower.has(lower)) {
      hasCollision = true;
      break;
    }
    seenLower.add(lower);
  }
  if (!hasCollision) return;
  const liveIds = liveSheetsCoreIds(doc);
  const resolved = resolveUniqueSheetsCoreNames(doc, liveIds);
  for (let i = 0; i < liveIds.length; i++) {
    const sheetId = liveIds[i];
    const uniqueName = resolved[i];
    const current = sheets.get(sheetId);
    if (current && current.name !== uniqueName) {
      sheets.set(sheetId, { ...current, name: uniqueName });
      touched.add(sheetId);
    }
  }
}

export type SheetsCoreBackendOptions = {
  documentId?: string;
  onAssetUrlReady?: () => void;
  fetchAssetObjectUrl?: typeof createOfficeAssetObjectUrl;
};

/**
 * `sheets_core` OOXML Loro backend for live `.xlsx` / `.xlsm` editing.
 */
export function createSheetsCoreBackend(
  options: SheetsCoreBackendOptions = {}
): SpreadsheetStorageBackend {
  let pending: SheetsCorePendingChanges = {
    ...nothingSheetsCorePending(),
    full: true,
  };
  let cache: SheetsCoreHydrationCache | undefined;
  let disposed = false;
  const abortController = new AbortController();
  const assetUrls = new Map<string, string>();
  const ownedRevokers: Array<() => void> = [];
  const inFlight = new Set<string>();
  const failedAssets = new Set<string>();
  const fetchObjectUrl =
    options.fetchAssetObjectUrl ?? createOfficeAssetObjectUrl;

  function registerOwnedUrl(key: string, handle: OfficeAssetObjectUrl) {
    if (disposed) {
      handle.revoke();
      return;
    }
    ownedRevokers.push(handle.revoke);
    assetUrls.set(key, handle.url);
    options.onAssetUrlReady?.();
  }

  function registerPreviewUrl(key: string, url: string) {
    if (disposed) {
      URL.revokeObjectURL(url);
      return;
    }
    if (!assetUrls.has(key)) {
      let revoked = false;
      ownedRevokers.push(() => {
        if (revoked) return;
        revoked = true;
        URL.revokeObjectURL(url);
      });
      assetUrls.set(key, url);
      options.onAssetUrlReady?.();
    } else {
      URL.revokeObjectURL(url);
    }
  }

  async function loadAssetUrl(
    documentId: string,
    key: string,
    contentType: string
  ): Promise<void> {
    try {
      const handle = await fetchObjectUrl(documentId, key, {
        signal: abortController.signal,
        contentType,
      });
      if (!isSafeInlineRasterImageType(handle.blob.type)) {
        handle.revoke();
        failedAssets.add(key);
        return;
      }
      registerOwnedUrl(key, handle);
    } catch {
      if (!abortController.signal.aborted) {
        failedAssets.add(key);
      }
    } finally {
      inFlight.delete(key);
    }
  }

  return {
    kind: 'sheets-core',
    createHistory(doc, onChange) {
      const undoManager = new UndoManager(doc, {
        mergeInterval: 0,
        maxUndoSteps: 100,
        onPush: () => {
          onChange();
          return { value: null, cursors: [] };
        },
      });
      return {
        canUndo: () => undoManager.canUndo(),
        canRedo: () => undoManager.canRedo(),
        undo: () => {
          undoManager.undo();
          return undefined;
        },
        redo: () => {
          undoManager.redo();
          return undefined;
        },
        pause: () => undoManager.pause(),
        resume: () => undoManager.resume(),
        free: () => undoManager.free(),
      };
    },
    markFullRefresh() {
      pending = { ...nothingSheetsCorePending(), full: true };
    },
    markRegistryRefresh() {
      pending.full = true;
    },
    record(batch) {
      for (const event of batch.events) {
        recordSheetsCoreEvent(event, pending, failedAssets);
      }
    },
    apply(doc, currentWorkbook, setWorkbook) {
      const changes = pending;
      pending = nothingSheetsCorePending();

      if (changes.full || !cache) {
        const hydrated = readSheetsCoreWorkbook(doc);
        cache = hydrated.cache;
        setWorkbook(hydrated.sheets);
        return undefined;
      }

      if (changes.assets) {
        const refreshed = readSheetsCoreAssets(doc);
        cache.assetsByPartPath = refreshed.byPartPath;
        cache.assetsByBlobRef = refreshed.byBlobRef;
      }

      const sheets = new Map(currentWorkbook.map((sheet) => [sheet.id, sheet]));
      const changed: SpreadsheetChanges = new Map();
      const touched = new Set<string>();

      applySheetsCoreRenames(doc, changes.sheetRenames, sheets, touched);

      for (const [sheetId, entries] of changes.cells) {
        const sheet = sheets.get(sheetId);
        if (!sheet) {
          const hydrated = readSheetsCoreWorkbook(doc);
          cache = hydrated.cache;
          setWorkbook(hydrated.sheets);
          return undefined;
        }
        let maxRow = sheet.layout.rowCount;
        let maxCol = sheet.layout.columnCount;
        for (const [cellRef, rawJson] of entries) {
          if (applySheetsCoreCellDiff(cache, sheet, cellRef, rawJson)) {
            let addresses = changed.get(sheetId);
            if (!addresses) {
              addresses = new Set();
              changed.set(sheetId, addresses);
            }
            addresses.add(cellRef);
            touched.add(sheetId);
            const pos = parseCellAddress(cellRef);
            if (pos) {
              maxRow = Math.max(maxRow, pos.row + 1);
              maxCol = Math.max(maxCol, pos.column + 1);
            }
          }
        }
        if (
          maxRow > sheet.layout.rowCount ||
          maxCol > sheet.layout.columnCount
        ) {
          sheets.set(sheetId, {
            ...sheet,
            layout: {
              ...sheet.layout,
              rowCount: Math.min(maxRow, SPREADSHEET_MAX_ROWS),
              columnCount: Math.min(maxCol, SPREADSHEET_MAX_COLUMNS),
            },
          });
        }
      }

      if (!touched.size) return changed;
      setWorkbook(
        currentWorkbook.map((sheet) => sheets.get(sheet.id) ?? sheet)
      );
      return changed;
    },
    writeCells(doc, _currentWorkbook, sheetId, edits) {
      writeSheetsCoreCells(doc, sheetId, edits, cache);
    },
    writeSheets(doc, _currentWorkbook, changes) {
      for (const change of changes) {
        writeSheetsCoreCells(doc, change.sheetId, change.edits, cache, false);
      }
      doc.commit({ origin: 'sheets-core-edit' });
    },
    addSheet: (doc, name) => addSheetsCoreSheet(doc, name),
    renameSheet: (doc, id, name) => renameSheetsCoreSheet(doc, id, name),
    moveSheet: (doc, id, index) => reorderSheetsCoreSheet(doc, id, index),
    duplicateSheet(doc, id) {
      const sheetsMap = doc.getMap(SHEETS_CONTAINER);
      const source = sheetsMap.get(id);
      const rawName =
        source instanceof LoroMap ? source.get('name') : undefined;
      const sourceName =
        typeof rawName === 'string' && rawName ? rawName : 'Sheet';
      const usedNames = new Set(
        liveSheetsCoreIds(doc)
          .map((liveId) => {
            const entry = sheetsMap.get(liveId);
            const name =
              entry instanceof LoroMap ? entry.get('name') : undefined;
            return typeof name === 'string' ? name.toLowerCase() : '';
          })
          .filter(Boolean)
      );
      let copyName = `${sliceUtf16Safe(sourceName, 26)} Copy`.trim();
      if (usedNames.has(copyName.toLowerCase())) {
        let suffix = 2;
        for (;;) {
          const ending = ` Copy ${suffix++}`;
          copyName =
            `${sliceUtf16Safe(sourceName, 31 - ending.length)}${ending}`.trim();
          if (!usedNames.has(copyName.toLowerCase())) break;
        }
      }
      const createdId = addSheetsCoreSheet(doc, copyName, undefined, false);
      const cellsRoot = doc.getMap(CELLS_CONTAINER);
      const sourceCells = cellsRoot.get(id);
      const targetCells = cellsRoot.get(createdId);
      if (sourceCells instanceof LoroMap && targetCells instanceof LoroMap) {
        let copiedFormula = false;
        for (const key of sourceCells.keys()) {
          const val = sourceCells.get(key);
          if (typeof val === 'string') {
            targetCells.set(key, val);
            if (
              !copiedFormula &&
              isFormulaValue(parseStoredCellJson(val)?.value)
            ) {
              copiedFormula = true;
            }
          }
        }
        if (copiedFormula) {
          doc.getMap(SHEETS_META_CONTAINER).set('formulas_dirty', true);
        }
      }
      doc.commit({ origin: 'sheets-core-duplicate' });
      return createdId;
    },
    deleteSheet: (doc, id) => deleteSheetsCoreSheet(doc, id),
    appendRows() {
      // `sheets_core` expands worksheet rows dynamically as cells are edited.
    },
    appendColumns() {
      // `sheets_core` expands worksheet columns dynamically as cells are edited.
    },
    resizeColumn() {
      // Column width XML mutation is preserved losslessly in `sheets_core` v1.
    },
    setMetadata(doc, currentWorkbook, sheetId, metadata) {
      const sheet = currentWorkbook.find((item) => item.id === sheetId);
      const prevDrawings = sheet?.metadata?.drawings ?? [];
      const nextDrawings = metadata.drawings ?? [];
      if (prevDrawings.length || nextDrawings.length) {
        syncSheetsCoreDrawingMutations(
          doc,
          sheetId,
          prevDrawings,
          nextDrawings,
          {
            layout: sheet?.layout,
            rowHeights: sheet?.metadata?.rowHeights,
          }
        );
      }
    },
    applyStructure(doc, expected, next) {
      for (const sheet of next) {
        const previous = expected.find((item) => item.id === sheet.id);
        if (!previous) continue;
        const edits: SpreadsheetCellEdits = {};
        for (const address of new Set([
          ...Object.keys(previous.cells),
          ...Object.keys(sheet.cells),
        ])) {
          if (previous.cells[address]?.value !== sheet.cells[address]?.value) {
            edits[address] = sheet.cells[address]
              ? { value: sheet.cells[address].value }
              : null;
          }
        }
        if (Object.keys(edits).length) {
          writeSheetsCoreCells(doc, sheet.id, edits, cache, false);
        }
      }
      doc.commit({ origin: 'sheets-core-structure' });
    },
    images() {
      // `.xlsx`/`.xlsm` exports go through backend `GET /documents/{id}/export`.
      return {};
    },
    image(_doc, key) {
      const cached = assetUrls.get(key);
      if (cached) return cached;
      if (
        disposed ||
        !options.documentId ||
        !key.startsWith('doc:') ||
        inFlight.has(key) ||
        failedAssets.has(key)
      ) {
        return undefined;
      }
      const descriptor = cache?.assetsByBlobRef.get(key);
      if (
        !descriptor ||
        !isSafeInlineRasterImageType(descriptor.content_type)
      ) {
        return undefined;
      }
      inFlight.add(key);
      fireAndForget(
        loadAssetUrl(options.documentId, key, descriptor.content_type),
        'sheets-core-asset-fetch'
      );
      return undefined;
    },
    insertOfficeImage(doc, input) {
      const drawingId = insertSheetsCoreImage(doc, {
        sheetId: input.sheetId,
        asset: input.asset,
        from: input.from,
        width: input.width,
        height: input.height,
        name: input.name,
        description: input.description,
      });
      if (input.previewUrl) {
        if (isSafeInlineRasterImageType(input.asset.content_type)) {
          registerPreviewUrl(input.asset.blob_ref, input.previewUrl);
        } else {
          URL.revokeObjectURL(input.previewUrl);
        }
      }
      return drawingId;
    },
    officeAssetDescriptor(blobRef) {
      return cache?.assetsByBlobRef.get(blobRef);
    },
    dispose() {
      disposed = true;
      abortController.abort();
      for (const revoke of ownedRevokers.splice(0)) revoke();
      assetUrls.clear();
      inFlight.clear();
      failedAssets.clear();
    },
  };
}
