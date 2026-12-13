import {
  type DrawingPoint,
  validImageKey,
  validImageUrl,
} from '@macro-inc/spreadsheet/sheet-drawings';
import type { SheetTable } from '@macro-inc/spreadsheet/sheet-tables';
import {
  readSpreadsheetSheets,
  type SpreadsheetSheet,
} from '@macro-inc/spreadsheet/spreadsheet-sheet-registry';
import {
  type SheetChanges,
  tableEditChanges,
} from '@macro-inc/spreadsheet/table-edits';
import {
  readSheetMetadata,
  readSpreadsheetTables,
  writeSheetMetadata,
} from '@macro-inc/spreadsheet/table-storage';
import {
  parseWorkbookMetadata,
  type WorkbookSheetMetadata,
} from '@macro-inc/spreadsheet/workbook-metadata';
import type { LoroDoc, LoroEventBatch } from 'loro-crdt';
import {
  isSheetsCoreDoc,
  type SheetsCoreAssetDescriptor,
} from '../core/sheets-core-backend';
import {
  appendSpreadsheetAxis,
  appendSpreadsheetRows,
  applySpreadsheetCellEntry,
  createSpreadsheetEntryReader,
  DEFAULT_COLUMN_WIDTH,
  DEFAULT_SHEET_ID,
  MAX_COLUMN_WIDTH,
  MIN_COLUMN_WIDTH,
  parseCellAddress,
  readSpreadsheetCells,
  resizeSpreadsheetColumn,
  SPREADSHEET_CELL_MAPS,
  SPREADSHEET_COLUMNS,
  SPREADSHEET_DEFAULT_STYLE,
  SPREADSHEET_MAX_COLUMNS,
  SPREADSHEET_MAX_ROWS,
  SPREADSHEET_ROWS,
  type SpreadsheetCellEdits,
  type SpreadsheetCells,
  type SpreadsheetEntryReader,
  type SpreadsheetLayout,
  splitSpreadsheetSheetKey,
  spreadsheetSheetKey,
  validateSpreadsheetCellEdits,
  writeSpreadsheetCells,
} from '../core/spreadsheet-document';
import { createSpreadsheetHistory } from '../core/spreadsheet-history';
import {
  addSpreadsheetSheet,
  deleteSpreadsheetSheet,
  duplicateSpreadsheetSheet,
  moveSpreadsheetSheet,
  readSpreadsheetImages,
  readSpreadsheetWorkbook,
  renameSpreadsheetSheet,
  type SpreadsheetWorkbookSheet,
} from '../core/workbook-document';

/** Changed cell addresses per sheet; `undefined` means every cell. */
export type SpreadsheetChanges = Map<string, Set<string> | undefined>;

export type SpreadsheetHistoryHandle = {
  canUndo: () => boolean;
  canRedo: () => boolean;
  undo: () => string | undefined;
  redo: () => string | undefined;
  pause: () => void;
  resume: () => void;
  free: () => void;
};

export type OfficeImageInsertInput = {
  sheetId: string;
  asset: SheetsCoreAssetDescriptor;
  previewUrl?: string;
  from: DrawingPoint;
  width: number;
  height: number;
  name?: string;
  description?: string;
};

export type SpreadsheetStorageBackend = {
  readonly kind: 'native' | 'sheets-core';
  createHistory: (
    doc: LoroDoc,
    onChange: () => void
  ) => SpreadsheetHistoryHandle;
  markFullRefresh: () => void;
  markRegistryRefresh: () => void;
  record: (
    batch: LoroEventBatch,
    currentWorkbook: SpreadsheetWorkbookSheet[]
  ) => void;
  apply: (
    doc: LoroDoc,
    currentWorkbook: SpreadsheetWorkbookSheet[],
    setWorkbook: (next: SpreadsheetWorkbookSheet[]) => void,
    imported?: Map<string, SpreadsheetCells>
  ) => SpreadsheetChanges | undefined;
  writeCells: (
    doc: LoroDoc,
    currentWorkbook: SpreadsheetWorkbookSheet[],
    sheetId: string,
    edits: SpreadsheetCellEdits
  ) => void;
  writeSheets: (
    doc: LoroDoc,
    currentWorkbook: SpreadsheetWorkbookSheet[],
    changes: SheetChanges,
    origin: string
  ) => void;
  addSheet: (doc: LoroDoc, name?: string) => string;
  renameSheet: (doc: LoroDoc, id: string, name: string) => void;
  moveSheet: (doc: LoroDoc, id: string, index: number) => void;
  duplicateSheet: (doc: LoroDoc, id: string) => string;
  deleteSheet: (
    doc: LoroDoc,
    id: string,
    read?: Parameters<typeof deleteSpreadsheetSheet>[2]
  ) => void;
  appendRows: (doc: LoroDoc, count: number, sheetId: string) => void;
  appendColumns: (doc: LoroDoc, count: number, sheetId: string) => void;
  resizeColumn: (
    doc: LoroDoc,
    column: number,
    width: number,
    sheetId: string
  ) => void;
  setMetadata: (
    doc: LoroDoc,
    currentWorkbook: SpreadsheetWorkbookSheet[],
    sheetId: string,
    metadata: WorkbookSheetMetadata,
    images: Record<string, string>
  ) => void;
  applyStructure: (
    doc: LoroDoc,
    expected: SpreadsheetWorkbookSheet[],
    next: SpreadsheetWorkbookSheet[]
  ) => void;
  images: (doc: LoroDoc, keys: Iterable<string>) => Record<string, string>;
  image: (doc: LoroDoc, key: string) => string | undefined;
  insertOfficeImage?: (doc: LoroDoc, input: OfficeImageInsertInput) => string;
  officeAssetDescriptor?: (
    blobRef: string
  ) => SheetsCoreAssetDescriptor | undefined;
  dispose: () => void;
};

const CELL_MAPS = new Set(SPREADSHEET_CELL_MAPS);
const LAYOUT_MAPS = new Set([
  'spreadsheetColumnWidths',
  'spreadsheetRowAdditions',
  'spreadsheetColumnAdditions',
]);
const REGISTRY_MAPS = new Set([
  'spreadsheetSheetNames',
  'spreadsheetSheetOrder',
  'spreadsheetDeletedSheets',
  'spreadsheetSheetRevivals',
  'spreadsheetSheetRetentions',
]);

type NativePendingChanges = {
  full: boolean;
  registry: boolean;
  cells: Map<string, Map<string, unknown>>;
  layout: Set<string>;
  metadata: Set<string>;
  tables: boolean;
};

const nothingNativePending = (): NativePendingChanges => ({
  full: false,
  registry: false,
  cells: new Map(),
  layout: new Set(),
  metadata: new Set(),
  tables: false,
});

function nativeSheetLayout(
  doc: LoroDoc,
  sheetId: string,
  cells: SpreadsheetCells
): SpreadsheetLayout {
  const prefix = sheetId === DEFAULT_SHEET_ID ? undefined : `${sheetId}!`;
  const entries = (name: string) =>
    Object.entries(doc.getMap(name).toJSON()).flatMap(([key, value]) => {
      if (prefix)
        return key.startsWith(prefix)
          ? [[key.slice(prefix.length), value] as const]
          : [];
      return key.includes('!') ? [] : [[key, value] as const];
    });
  const allocated = (name: string, initial: number, limit: number) =>
    entries(name).reduce(
      (count, [, value]) =>
        typeof value === 'number' && Number.isInteger(value) && value > 0
          ? count + Math.min(value, limit)
          : count,
      initial
    );
  let rowCount = allocated(
    'spreadsheetRowAdditions',
    SPREADSHEET_ROWS,
    SPREADSHEET_MAX_ROWS
  );
  let columnCount = allocated(
    'spreadsheetColumnAdditions',
    SPREADSHEET_COLUMNS,
    SPREADSHEET_MAX_COLUMNS
  );
  for (const address in cells) {
    const position = parseCellAddress(address);
    if (!position) continue;
    if (position.row >= rowCount) rowCount = position.row + 1;
    if (position.column >= columnCount) columnCount = position.column + 1;
  }
  const columnWidths: Record<number, number> = {};
  for (const [key, value] of entries('spreadsheetColumnWidths')) {
    const column = Number(key);
    if (
      Number.isInteger(column) &&
      column >= 0 &&
      column < SPREADSHEET_MAX_COLUMNS &&
      typeof value === 'number' &&
      Number.isFinite(value)
    )
      columnWidths[column] = Math.max(
        MIN_COLUMN_WIDTH,
        Math.min(MAX_COLUMN_WIDTH, value)
      );
  }
  return {
    rowCount: Math.min(rowCount, SPREADSHEET_MAX_ROWS),
    columnCount: Math.min(columnCount, SPREADSHEET_MAX_COLUMNS),
    columnWidths,
  };
}

/**
 * Native Macro `spreadsheet*` flat-map backend (100% preserved behavior).
 */
export function createNativeSpreadsheetBackend(): SpreadsheetStorageBackend {
  let pending: NativePendingChanges = { ...nothingNativePending(), full: true };
  const imageCache = new Map<string, string>();

  const readSheet = (
    doc: LoroDoc,
    sheet: SpreadsheetSheet,
    readEntries: SpreadsheetEntryReader,
    tables: SheetTable[] | undefined,
    imported?: Map<string, SpreadsheetCells>
  ): SpreadsheetWorkbookSheet => {
    const cells =
      imported?.get(sheet.id) ??
      readSpreadsheetCells(doc, sheet.id, readEntries);
    return {
      ...sheet,
      metadata: readSheetMetadata(doc, sheet.id, tables),
      cells,
      layout: nativeSheetLayout(doc, sheet.id, cells),
    };
  };

  function writeSheets(
    doc: LoroDoc,
    currentWorkbook: SpreadsheetWorkbookSheet[],
    changes: SheetChanges,
    origin: string
  ) {
    for (const change of changes) {
      if (!currentWorkbook.some((sheet) => sheet.id === change.sheetId))
        throw new Error('This sheet no longer exists.');
      validateSpreadsheetCellEdits(change.edits);
      if (
        change.metadata &&
        !parseWorkbookMetadata(JSON.stringify(change.metadata))
      )
        throw new Error('Invalid sheet layout.');
    }
    for (const change of changes) {
      writeSpreadsheetCells(doc, change.edits, change.sheetId, false);
      if (change.metadata)
        writeSheetMetadata(doc, change.sheetId, change.metadata);
    }
    doc.commit({ origin });
  }

  return {
    kind: 'native',
    createHistory: (doc, onChange) => createSpreadsheetHistory(doc, onChange),
    markFullRefresh() {
      pending = { ...nothingNativePending(), full: true };
    },
    markRegistryRefresh() {
      pending.registry = true;
    },
    record(batch, currentWorkbook) {
      for (const event of batch.events) {
        const root = event.path[0];
        if (
          event.path.length !== 1 ||
          typeof root !== 'string' ||
          event.diff.type !== 'map'
        ) {
          pending.full = true;
          continue;
        }
        const updated = event.diff.updated;
        if (CELL_MAPS.has(root)) {
          let entries = pending.cells.get(root);
          if (!entries) {
            entries = new Map();
            pending.cells.set(root, entries);
          }
          let sheetId: string | undefined;
          let known = true;
          for (const key of Object.keys(updated)) {
            const separator = key.indexOf('!');
            const id =
              separator === -1 ? DEFAULT_SHEET_ID : key.slice(0, separator);
            if (id !== sheetId) {
              sheetId = id;
              known = currentWorkbook.some((sheet) => sheet.id === id);
            }
            if (known) entries.set(key, updated[key]);
          }
        } else if (LAYOUT_MAPS.has(root)) {
          for (const key of Object.keys(updated))
            pending.layout.add(splitSpreadsheetSheetKey(key).sheetId);
        } else if (root === 'spreadsheetSheetMetadata') {
          for (const key of Object.keys(updated)) pending.metadata.add(key);
        } else if (root === 'spreadsheetTables') pending.tables = true;
        else if (REGISTRY_MAPS.has(root)) pending.registry = true;
      }
    },
    apply(doc, currentWorkbook, setWorkbook, imported) {
      const changes = pending;
      pending = nothingNativePending();
      if (changes.full) {
        setWorkbook(readSpreadsheetWorkbook(doc));
        return undefined;
      }
      const sheets = new Map(currentWorkbook.map((sheet) => [sheet.id, sheet]));
      const changed: SpreadsheetChanges = new Map();
      const touched = new Set<string>();
      let order = currentWorkbook.map((sheet) => sheet.id);
      let tables: Map<string, SheetTable[]> | undefined;
      if (changes.registry) {
        const registry = readSpreadsheetSheets(doc);
        order = registry.map((sheet) => sheet.id);
        tables = readSpreadsheetTables(doc, order);
        let readEntries: SpreadsheetEntryReader | undefined;
        for (const sheet of registry) {
          const current = sheets.get(sheet.id);
          if (!current) {
            readEntries ??= createSpreadsheetEntryReader(doc);
            sheets.set(
              sheet.id,
              readSheet(doc, sheet, readEntries, tables.get(sheet.id), imported)
            );
            changed.set(sheet.id, undefined);
          } else if (current.name !== sheet.name) {
            sheets.set(sheet.id, { ...current, name: sheet.name });
            touched.add(sheet.id);
          }
        }
      }
      const extents = new Map<string, { rows: number; columns: number }>();
      for (const [map, entries] of changes.cells) {
        for (const [key, value] of entries) {
          const { sheetId, field } = splitSpreadsheetSheetKey(key);
          const sheet = sheets.get(sheetId);
          const position = parseCellAddress(field);
          if (
            !sheet ||
            !position ||
            (changed.has(sheetId) && !changed.get(sheetId))
          )
            continue;
          const next = applySpreadsheetCellEntry(
            sheet.cells[field],
            map,
            value
          );
          if (next) sheet.cells[field] = next;
          else delete sheet.cells[field];
          let addresses = changed.get(sheetId);
          if (!addresses) {
            addresses = new Set();
            changed.set(sheetId, addresses);
          }
          addresses.add(field);
          touched.add(sheetId);
          const extent = extents.get(sheetId) ?? { rows: 0, columns: 0 };
          extent.rows = Math.max(extent.rows, position.row + 1);
          extent.columns = Math.max(extent.columns, position.column + 1);
          extents.set(sheetId, extent);
          if (
            !next &&
            (position.row + 1 >= sheet.layout.rowCount ||
              position.column + 1 >= sheet.layout.columnCount)
          )
            changes.layout.add(sheetId);
        }
      }
      for (const id of changes.layout) {
        const sheet = sheets.get(id);
        if (!sheet) continue;
        sheets.set(id, {
          ...sheet,
          layout: nativeSheetLayout(doc, id, sheet.cells),
        });
        touched.add(id);
      }
      for (const [id, extent] of extents) {
        const sheet = sheets.get(id);
        if (!sheet || changes.layout.has(id)) continue;
        if (
          extent.rows > sheet.layout.rowCount ||
          extent.columns > sheet.layout.columnCount
        )
          sheets.set(id, {
            ...sheet,
            layout: {
              ...sheet.layout,
              rowCount: Math.max(sheet.layout.rowCount, extent.rows),
              columnCount: Math.max(sheet.layout.columnCount, extent.columns),
            },
          });
      }
      if (changes.tables) tables ??= readSpreadsheetTables(doc, order);
      for (const id of order) {
        const sheet = sheets.get(id);
        if (!sheet || (!changes.metadata.has(id) && !tables)) continue;
        const sheetTables = tables ? tables.get(id) : sheet.metadata?.tables;
        if (
          !changes.metadata.has(id) &&
          JSON.stringify(sheetTables ?? []) ===
            JSON.stringify(sheet.metadata?.tables ?? [])
        )
          continue;
        sheets.set(id, {
          ...sheet,
          metadata: readSheetMetadata(doc, id, sheetTables),
        });
        touched.add(id);
      }
      if (!changes.registry && !touched.size) return changed;
      setWorkbook(order.flatMap((id) => sheets.get(id) ?? []));
      return changed;
    },
    writeCells(doc, currentWorkbook, sheetId, edits) {
      const changes = tableEditChanges(currentWorkbook, sheetId, edits);
      if (changes)
        writeSheets(doc, currentWorkbook, changes, 'spreadsheet-edit');
      else writeSpreadsheetCells(doc, edits, sheetId);
    },
    writeSheets,
    addSheet: (doc, name) => addSpreadsheetSheet(doc, name),
    renameSheet: (doc, id, name) => renameSpreadsheetSheet(doc, id, name),
    moveSheet: (doc, id, index) => moveSpreadsheetSheet(doc, id, index),
    duplicateSheet: (doc, id) => duplicateSpreadsheetSheet(doc, id),
    deleteSheet: (doc, id, read) => deleteSpreadsheetSheet(doc, id, read),
    appendRows: (doc, count, sheetId) =>
      appendSpreadsheetRows(doc, count, sheetId),
    appendColumns: (doc, count, sheetId) =>
      appendSpreadsheetAxis(doc, 'column', count, sheetId),
    resizeColumn: (doc, column, width, sheetId) =>
      resizeSpreadsheetColumn(doc, column, width, sheetId),
    setMetadata(doc, _currentWorkbook, sheetId, metadata, images) {
      if (!parseWorkbookMetadata(JSON.stringify(metadata)))
        throw new Error('Invalid sheet layout.');
      const stored = doc.getMap('spreadsheetImages');
      for (const [key, url] of Object.entries(images)) {
        if (!validImageKey(key) || !validImageUrl(url))
          throw new Error('This image cannot be stored.');
        if (stored.get(key) === undefined) stored.set(key, url);
      }
      writeSheetMetadata(doc, sheetId, metadata);
      doc.commit({ origin: 'spreadsheet-layout' });
    },
    applyStructure(doc, expected, next) {
      for (const sheet of next) {
        validateSpreadsheetCellEdits(sheet.cells);
        if (
          sheet.metadata &&
          !parseWorkbookMetadata(JSON.stringify(sheet.metadata))
        )
          throw new Error(
            'The changed layout would exceed the supported sheet size.'
          );
      }
      for (const sheet of next) {
        const previous = expected.find((item) => item.id === sheet.id)!;
        const edits: SpreadsheetCellEdits = {};
        for (const address of new Set([
          ...Object.keys(previous.cells),
          ...Object.keys(sheet.cells),
        ])) {
          if (
            JSON.stringify(previous.cells[address]) !==
            JSON.stringify(sheet.cells[address])
          )
            edits[address] = sheet.cells[address]
              ? { ...SPREADSHEET_DEFAULT_STYLE, ...sheet.cells[address] }
              : null;
        }
        writeSpreadsheetCells(doc, edits, sheet.id, false);
        if (
          JSON.stringify(previous.metadata) !== JSON.stringify(sheet.metadata)
        )
          writeSheetMetadata(doc, sheet.id, sheet.metadata);
        for (const key of new Set([
          ...Object.keys(previous.layout.columnWidths),
          ...Object.keys(sheet.layout.columnWidths),
        ])) {
          if (
            previous.layout.columnWidths[Number(key)] !==
            sheet.layout.columnWidths[Number(key)]
          )
            resizeSpreadsheetColumn(
              doc,
              Number(key),
              sheet.layout.columnWidths[Number(key)] ?? DEFAULT_COLUMN_WIDTH,
              sheet.id,
              false
            );
        }
        for (const [map, addition] of [
          [
            'spreadsheetRowAdditions',
            sheet.layout.rowCount - previous.layout.rowCount,
          ],
          [
            'spreadsheetColumnAdditions',
            sheet.layout.columnCount - previous.layout.columnCount,
          ],
        ] as const)
          if (addition > 0)
            doc
              .getMap(map)
              .set(
                spreadsheetSheetKey(crypto.randomUUID(), sheet.id),
                addition
              );
      }
      doc.commit({ origin: 'spreadsheet-axis-change' });
    },
    images: (doc, keys) => readSpreadsheetImages(doc, new Set(keys)),
    image(doc, key) {
      let url = imageCache.get(key);
      if (url === undefined) {
        url = readSpreadsheetImages(doc, [key])[key];
        if (url !== undefined) imageCache.set(key, url);
      }
      return url;
    },
    dispose() {
      imageCache.clear();
    },
  };
}

import {
  createSheetsCoreBackend,
  type SheetsCoreBackendOptions,
} from './sheets-core-store-backend';

export { createSheetsCoreBackend, type SheetsCoreBackendOptions };

/** Selects the matching backend at hydrate time based on the Loro document schema. */
export function createSpreadsheetStorageBackend(
  doc: LoroDoc,
  options?: SheetsCoreBackendOptions
): SpreadsheetStorageBackend {
  return isSheetsCoreDoc(doc)
    ? createSheetsCoreBackend(options)
    : createNativeSpreadsheetBackend();
}
