import type { SheetChanges } from '@macro-inc/spreadsheet/table-edits';
import type { WorkbookSheetMetadata } from '@macro-inc/spreadsheet/workbook-metadata';
import { leadingAndTrailing, throttle } from '@solid-primitives/scheduled';
import type { LoroDoc } from 'loro-crdt';
import {
  type Accessor,
  batch,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import type { SpreadsheetDocumentSource } from '../context/spreadsheet-source';
import {
  DEFAULT_SHEET_ID,
  freshSpreadsheetCells,
  SPREADSHEET_COLUMNS,
  SPREADSHEET_ROWS,
  type SpreadsheetCellEdits,
  type SpreadsheetCells,
  type SpreadsheetSelection,
} from '../core/spreadsheet-document';
import {
  type deleteSpreadsheetSheet,
  prepareSpreadsheetImport,
  registerSpreadsheetImport,
  SPREADSHEET_IMPORT_CHUNK_CELLS,
  type SpreadsheetSheetInput,
  type SpreadsheetWorkbookSheet,
  writeSpreadsheetImportCells,
} from '../core/workbook-document';
import { yieldToPage } from '../core/yield-to-page';
import {
  createNativeSpreadsheetBackend,
  createSpreadsheetStorageBackend,
  type OfficeImageInsertInput,
  type SheetsCoreBackendOptions,
  type SpreadsheetChanges,
  type SpreadsheetHistoryHandle,
  type SpreadsheetStorageBackend,
} from './spreadsheet-storage-backend';

export type { SpreadsheetChanges } from './spreadsheet-storage-backend';

export type SpreadsheetImportOptions = {
  /** Called with the fraction of cells written. */
  onProgress?: (fraction: number) => void;
  /** Images the imported sheets draw, by key. */
  images?: Record<string, string>;
};

/** How many changes collaborators have made to the document. */
function remoteChangeCount(doc: LoroDoc) {
  let count = 0;
  for (const [peer, counter] of doc.oplogVersion().toJSON())
    if (peer !== doc.peerIdStr) count += counter;
  return count;
}

/**
 * Whether a sheet's layout or metadata changed since `expected` was read, or
 * the sheet was removed. `revision` counts only cell changes, so a structural
 * edit checks these too before writing its shifted copies over them.
 */
function sheetLayoutChanged(
  live: SpreadsheetWorkbookSheet[],
  expected: SpreadsheetWorkbookSheet[]
) {
  const sheets = new Map(live.map((sheet) => [sheet.id, sheet]));
  return expected.some((sheet) => {
    const current = sheets.get(sheet.id);
    return (
      !current ||
      current.layout.rowCount !== sheet.layout.rowCount ||
      current.layout.columnCount !== sheet.layout.columnCount ||
      JSON.stringify(current.layout.columnWidths) !==
        JSON.stringify(sheet.layout.columnWidths) ||
      JSON.stringify(current.metadata) !== JSON.stringify(sheet.metadata)
    );
  });
}

export function createSpreadsheetStore(options: {
  documentId?: string;
  source: SpreadsheetDocumentSource;
  canEdit: Accessor<boolean>;
  fetchAssetObjectUrl?: SheetsCoreBackendOptions['fetchAssetObjectUrl'];
}) {
  const [workbook, setWorkbook] = createSignal<SpreadsheetWorkbookSheet[]>([
    {
      id: DEFAULT_SHEET_ID,
      name: 'Sheet1',
      cells: {},
      layout: {
        rowCount: SPREADSHEET_ROWS,
        columnCount: SPREADSHEET_COLUMNS,
        columnWidths: {},
      },
    },
  ]);
  const [selection, setLocalSelection] = createSignal<SpreadsheetSelection>();
  const selections = new Map<string, SpreadsheetSelection>();
  const publishSelection = leadingAndTrailing(
    throttle,
    options.source.setSelection,
    100
  );
  const [activeSheetId, setActiveSheetId] = createSignal(DEFAULT_SHEET_ID);
  const activeSheet = () =>
    workbook().find((sheet) => sheet.id === activeSheetId()) ?? workbook()[0];
  const cells = () => activeSheet().cells;
  const layout = () => activeSheet().layout;
  const [canUndo, setCanUndo] = createSignal(false);
  const [canRedo, setCanRedo] = createSignal(false);
  const [historyError, setHistoryError] = createSignal<string>();
  const [revision, setRevision] = createSignal(0);
  const [isOfficeWorkbook, setIsOfficeWorkbook] = createSignal(false);
  const [assetVersion, setAssetVersion] = createSignal(0);

  let backend: SpreadsheetStorageBackend = createNativeSpreadsheetBackend();
  let history: SpreadsheetHistoryHandle | undefined;
  let imported: Map<string, SpreadsheetCells> | undefined;
  const journal: {
    revision: number;
    changes: SpreadsheetChanges | undefined;
  }[] = [];

  let listen: (() => () => void) | undefined;
  let unsubscribe: (() => void) | undefined;

  const refresh = () => {
    const doc = options.source.doc();
    if (doc) {
      batch(() => {
        const changes = backend.apply(doc, workbook(), setWorkbook, imported);
        if (!changes || changes.size) {
          const next = revision() + 1;
          journal.push({ revision: next, changes });
          if (journal.length > 200) journal.splice(0, journal.length - 200);
          setRevision(next);
        }
        const sheets = workbook();
        if (!sheets.some((sheet) => sheet.id === activeSheetId())) {
          setActiveSheet(sheets[0].id);
        }
      });
    }
    setCanUndo(history?.canUndo() ?? false);
    setCanRedo(history?.canRedo() ?? false);
  };

  /** Cells changed after `since`, or undefined when a full read is needed. */
  const changesSince = (since: number): SpreadsheetChanges | undefined => {
    if (since === revision()) return new Map();
    const first = journal.findIndex((entry) => entry.revision > since);
    if (first < 0 || journal[first].revision !== since + 1) return undefined;
    const merged: SpreadsheetChanges = new Map();
    for (const { changes } of journal.slice(first)) {
      if (!changes) return undefined;
      for (const [sheetId, addresses] of changes) {
        if (merged.has(sheetId) && !merged.get(sheetId)) continue;
        if (!addresses) {
          merged.set(sheetId, undefined);
          continue;
        }
        let all = merged.get(sheetId);
        if (!all) {
          all = new Set();
          merged.set(sheetId, all);
        }
        for (const address of addresses) all.add(address);
      }
    }
    return merged;
  };

  // Loro is an external imperative system; subscribe only once hydration has
  // supplied its document. Resetting a sync session also replaces its backend and history.
  createEffect(
    on(options.source.doc, (doc) => {
      if (!doc) return;
      setHistoryError(undefined);
      const nextBackend = createSpreadsheetStorageBackend(doc, {
        documentId: options.documentId,
        onAssetUrlReady: () => setAssetVersion((version) => version + 1),
        fetchAssetObjectUrl: options.fetchAssetObjectUrl,
      });
      backend = nextBackend;
      setIsOfficeWorkbook(nextBackend.kind === 'sheets-core');

      const undo = nextBackend.createHistory(doc, () =>
        setHistoryError(undefined)
      );
      history = undo;
      nextBackend.markFullRefresh();
      listen = () =>
        doc.subscribe((eventBatch) => {
          nextBackend.record(eventBatch, workbook());
          refresh();
        });
      unsubscribe = listen();
      refresh();
      onCleanup(() => {
        unsubscribe?.();
        unsubscribe = listen = undefined;
        undo.free();
        if (history === undo) history = undefined;
        nextBackend.dispose();
      });
    })
  );

  const editable = () => options.source.ready() && options.canEdit();
  // A structural edit rewrites cells at new coordinates. Offline, it could
  // merge long after collaborators kept editing the old ones.
  const canShiftCoordinates = () =>
    options.source.status() === 'local' ||
    options.source.status() === 'connected';

  function setActiveSheet(id: string) {
    if (!workbook().some((sheet) => sheet.id === id)) return;
    publishSelection.clear();
    batch(() => {
      setActiveSheetId(id);
      setLocalSelection(selections.get(id));
      options.source.setSelection(selections.get(id));
    });
  }

  /**
   * Import sheets without holding the page: cells are written in small
   * commits under sheet ids no reader knows yet, and left out of history.
   * The final change registers the sheets; it is the import's undo step.
   */
  async function importSheets(
    inputs: SpreadsheetSheetInput[],
    replace: boolean,
    { onProgress, images }: SpreadsheetImportOptions = {}
  ): Promise<string[]> {
    const doc = options.source.doc();
    if (!doc || !editable()) return [];
    if (backend.kind === 'sheets-core') {
      if (replace) {
        throw new Error(
          'Replacing an entire Excel workbook is not supported; append sheets instead.'
        );
      }
      const createdIds: string[] = [];
      for (const input of inputs) {
        const id = backend.addSheet(doc, input.name);
        if (Object.keys(input.cells).length) {
          backend.writeCells(doc, workbook(), id, input.cells);
        }
        createdIds.push(id);
      }
      refresh();
      if (createdIds[0]) setActiveSheet(createdIds[0]);
      return createdIds;
    }

    const plan = prepareSpreadsheetImport(doc, inputs, replace, images);
    const check = () => {
      if (options.source.doc() !== doc || !editable())
        throw new Error('The spreadsheet closed or became view only.');
    };
    const undo = history;
    const remote = remoteChangeCount(doc);
    unsubscribe?.();
    unsubscribe = undefined;
    undo?.pause();
    let paused = !!undo;
    try {
      const formulas = await writeSpreadsheetImportCells(doc, plan, {
        chunk: SPREADSHEET_IMPORT_CHUNK_CELLS,
        pause: yieldToPage,
        check,
        onProgress,
      });
      undo?.resume();
      paused = false;
      registerSpreadsheetImport(doc, plan, formulas);
    } finally {
      if (paused) undo?.resume();
      if (options.source.doc() === doc) {
        backend.markRegistryRefresh();
        if (remoteChangeCount(doc) !== remote) backend.markFullRefresh();
        unsubscribe = listen?.();
      }
    }
    imported = new Map(
      plan.sheets.map(({ id, input }) => [
        id,
        freshSpreadsheetCells(input.cells),
      ])
    );
    try {
      refresh();
    } finally {
      imported = undefined;
    }
    const ids = plan.sheets.map(({ id }) => id);
    setActiveSheet(ids[0]);
    return ids;
  }

  return {
    cells,
    layout,
    workbook,
    revision,
    changesSince,
    isOfficeWorkbook,
    sheets: () => workbook().map(({ id, name }) => ({ id, name })),
    activeSheetId,
    activeSheet,
    selection,
    setActiveSheet,
    addSheet(name?: string) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      const id = backend.addSheet(doc, name);
      refresh();
      setActiveSheet(id);
      return id;
    },
    renameSheet(id: string, name: string) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.renameSheet(doc, id, name);
      refresh();
    },
    moveSheet(id: string, index: number) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.moveSheet(doc, id, index);
      refresh();
    },
    duplicateSheet(id: string) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      const created = backend.duplicateSheet(doc, id);
      refresh();
      setActiveSheet(created);
      return created;
    },
    /** `read` gives the calculated values charts keep from the sheet. */
    deleteSheet(
      id: string,
      read?: Parameters<typeof deleteSpreadsheetSheet>[2]
    ) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.deleteSheet(doc, id, read);
      refresh();
    },
    appendSheets: (
      inputs: SpreadsheetSheetInput[],
      importOptions?: SpreadsheetImportOptions
    ) => importSheets(inputs, false, importOptions),
    replaceWorkbook: (
      inputs: SpreadsheetSheetInput[],
      importOptions?: SpreadsheetImportOptions
    ) => importSheets(inputs, true, importOptions),
    /** The workbook's images by key, for export. */
    images: (keys: Iterable<string>) => {
      const doc = options.source.doc();
      return doc ? backend.images(doc, keys) : {};
    },
    /** One image's URL (native data URL or authenticated office objectURL). */
    image(key: string) {
      // Read `assetVersion()` so Solid re-evaluates once an async office asset URL resolves.
      assetVersion();
      const doc = options.source.doc();
      if (!doc) return;
      return backend.image(doc, key);
    },
    insertOfficeImage(input: Omit<OfficeImageInsertInput, 'sheetId'>) {
      const doc = options.source.doc();
      if (!doc || !editable() || !backend.insertOfficeImage) return;
      const mediaPath = backend.insertOfficeImage(doc, {
        ...input,
        sheetId: activeSheetId(),
      });
      refresh();
      return mediaPath;
    },
    officeAssetDescriptor(blobRef: string) {
      return backend.officeAssetDescriptor?.(blobRef);
    },
    rowCount: () => layout().rowCount,
    columnCount: () => layout().columnCount,
    appendColumns(count: number) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.appendColumns(doc, count, activeSheetId());
      refresh();
    },
    resizeColumn(column: number, width: number) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.resizeColumn(doc, column, width, activeSheetId());
      refresh();
    },
    /** `images` are stored with the change, as images it draws. */
    setMetadata(
      metadata: WorkbookSheetMetadata,
      images: Record<string, string> = {}
    ) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.setMetadata(doc, workbook(), activeSheetId(), metadata, images);
      refresh();
    },
    canChangeStructure: () => editable() && canShiftCoordinates(),
    applyStructure(
      expected: SpreadsheetWorkbookSheet[],
      next: SpreadsheetWorkbookSheet[],
      expectedRevision: number
    ) {
      const doc = options.source.doc();
      if (!doc || !editable())
        throw new Error('This spreadsheet is view only.');
      if (!canShiftCoordinates())
        throw new Error('Reconnect to insert, delete or move cells.');
      if (
        revision() !== expectedRevision ||
        sheetLayoutChanged(workbook(), expected)
      )
        throw new Error(
          'The workbook changed while moving cells. No changes were applied; try again.'
        );
      backend.applyStructure(doc, expected, next);
      refresh();
    },
    appendRows(count: number) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.appendRows(doc, count, activeSheetId());
      refresh();
    },
    ready: options.source.ready,
    error: () => options.source.error() ?? historyError(),
    status: options.source.status,
    peers: () =>
      options.source
        .peers()
        .filter(
          (peer) =>
            (peer.selection.sheetId ?? DEFAULT_SHEET_ID) === activeSheetId()
        ),
    canEdit: editable,
    canUndo: () => editable() && canUndo(),
    canRedo: () => editable() && canRedo(),
    setSelection(selection: SpreadsheetSelection | undefined) {
      const current = selection
        ? { ...selection, sheetId: activeSheetId() }
        : undefined;
      setLocalSelection(current);
      if (current) selections.set(activeSheetId(), current);
      else selections.delete(activeSheetId());
      publishSelection(current);
    },
    setSheetCells(id: string, edits: SpreadsheetCellEdits) {
      const doc = options.source.doc();
      if (!doc || !editable() || !workbook().some((sheet) => sheet.id === id))
        return;
      backend.writeCells(doc, workbook(), id, edits);
      refresh();
    },
    setCells(edits: SpreadsheetCellEdits) {
      const doc = options.source.doc();
      if (!doc || !editable()) return;
      backend.writeCells(doc, workbook(), activeSheetId(), edits);
      refresh();
    },
    /** Write cells and metadata of several sheets as one change, such as a
     * table rename and the formulas that refer to it. */
    editSheets(changes: SheetChanges) {
      const doc = options.source.doc();
      if (!doc || !editable() || !changes.length) return;
      backend.writeSheets(doc, workbook(), changes, 'spreadsheet-table');
      refresh();
    },
    undo() {
      if (!editable()) return;
      setHistoryError(history?.undo());
      refresh();
    },
    redo() {
      if (!editable()) return;
      setHistoryError(history?.redo());
      refresh();
    },
  };
}

export type SpreadsheetStore = ReturnType<typeof createSpreadsheetStore>;
