import { LoroDoc, LoroMap } from 'loro-crdt';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  CELLS_CONTAINER,
  EMPTY_CELLS_CANONICAL_HASH,
  OPC_ASSETS_CONTAINER,
  OPC_TYPES_CONTAINER,
  SHEET_ORDER_CONTAINER,
  SHEETS_CONTAINER,
  SHEETS_CORE_SCHEMA_VERSION,
  SHEETS_META_CONTAINER,
} from '../core/sheets-core-backend';
import type {
  WorkbookFileData,
  WorkbookFileExport,
} from '../core/workbook-file-types';
import { createSpreadsheetStore } from './create-spreadsheet-store';
import { createWorkbookActions } from './create-workbook-actions';
import { exportWorkbookFile, importWorkbookFile } from './workbook-file-client';

vi.mock('./workbook-file-client', () => ({
  importWorkbookFile: vi.fn(),
  exportWorkbookFile: vi.fn(),
}));
const cleanups: Array<() => void> = [];
afterEach(() => {
  for (const dispose of cleanups.splice(0)) dispose();
  vi.resetAllMocks();
});
const imported: WorkbookFileData = {
  sheets: [
    {
      name: 'Imported',
      cells: { A1: { value: '=2+2', bold: true } },
      rowCount: 200,
      columnWidths: {},
    },
  ],
  warnings: ['Charts are not supported.'],
};
const file = {
  name: 'budget.xlsx',
  size: 10,
  arrayBuffer: async () => new ArrayBuffer(10),
} as File;
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}
function setup() {
  const doc = new LoroDoc();
  cleanups.push(() => doc.free());
  return createRoot((dispose) => {
    cleanups.unshift(dispose);
    const [canEdit, setCanEdit] = createSignal(true);
    const [ready, setReady] = createSignal(true);
    const store = createSpreadsheetStore({
      canEdit,
      source: {
        doc: () => doc,
        ready: () => true,
        error: () => undefined,
        status: () => 'local',
        peers: () => [],
        setSelection: () => {},
      },
    });
    const onExport = vi.fn();
    const actions = createWorkbookActions({
      store,
      values: () => ({ sheet1: { A1: { display: '7', number: 7 } } }),
      calculationReady: ready,
      commit: () => {},
      onExport,
    });
    return { store, actions, setCanEdit, setReady, onExport, dispose };
  });
}

describe('workbook import and export actions', () => {
  it('previews all warnings without writing and imports as one undoable operation', async () => {
    const { store, actions } = setup();
    store.setCells({ A1: { value: 'original' } });
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel(file);
    expect(store.sheets()).toHaveLength(1);
    expect(store.cells().A1.value).toBe('original');
    expect(actions.preview()?.data.warnings).toEqual(imported.warnings);
    await actions.confirmImport();
    expect(store.sheets()).toHaveLength(2);
    expect(store.cells().A1.value).toBe('=2+2');
    store.undo();
    expect(store.sheets()).toHaveLength(1);
    expect(store.cells().A1.value).toBe('original');
  });

  it('shows the pending import before a long write holds the main thread', async () => {
    const { store, actions } = setup();
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel(file);
    const confirming = actions.confirmImport();
    expect(actions.importing()).toBe(true);
    expect(store.sheets()).toHaveLength(1);
    await actions.confirmImport();
    expect(store.sheets()).toHaveLength(1);
    await confirming;
    expect(actions.importing()).toBe(false);
    expect(store.sheets()).toHaveLength(2);
    expect(actions.preview()).toBeUndefined();
  });

  it('cancels without changes and refuses imports after permission revocation', async () => {
    const { store, actions, setCanEdit } = setup();
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel(file);
    actions.closePreview();
    expect(store.sheets()).toHaveLength(1);
    await actions.importExcel(file);
    setCanEdit(false);
    await actions.confirmImport();
    expect(store.sheets()).toHaveLength(1);
    expect(actions.preview()).toBeDefined();
  });

  it('does not replace edits that arrived after the preview opened', async () => {
    const { store, actions } = setup();
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel(file);
    actions.setImportMode('replace');
    store.setCells({ B1: { value: 'new work' } });
    await actions.confirmImport();
    expect(actions.importError()).toContain('changed since the preview');
    expect(store.cells().B1.value).toBe('new work');
    expect(store.sheets()).toHaveLength(1);
  });

  it('replaces and undoes the entire workbook when the preview is current', async () => {
    const { store, actions } = setup();
    store.setCells({ A1: { value: 'original' } });
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel(file);
    actions.setImportMode('replace');
    await actions.confirmImport();
    expect(store.activeSheet().name).toBe('Imported');
    expect(store.cells().A1.value).toBe('=2+2');
    store.undo();
    expect(store.activeSheet().name).toBe('Sheet1');
    expect(store.cells().A1.value).toBe('original');
  });

  it('shows parse failures and name conflicts without partially changing the workbook', async () => {
    const { store, actions } = setup();
    vi.mocked(importWorkbookFile).mockRejectedValueOnce(
      new Error('Encrypted workbook')
    );
    await actions.importExcel(file);
    expect(actions.notice()).toBe('Encrypted workbook');
    expect(actions.busy()).toBe('');
    vi.mocked(importWorkbookFile).mockResolvedValue({
      ...imported,
      sheets: [{ ...imported.sheets[0], name: 'Sheet1' }],
    });
    await actions.importExcel(file);
    await actions.confirmImport();
    expect(actions.importError()).toContain('already exists');
    expect(store.cells()).toEqual({});
    expect(store.sheets()).toHaveLength(1);
  });

  it('exports current formula caches and blocks export while calculation is pending', async () => {
    const { store, actions, onExport, setReady } = setup();
    store.setCells({ A1: { value: '=3+4' } });
    setReady(false);
    await actions.exportExcel();
    expect(exportWorkbookFile).not.toHaveBeenCalled();
    setReady(true);
    const bytes = new Uint8Array([1, 2, 3]);
    vi.mocked(exportWorkbookFile).mockResolvedValue({ bytes, warnings: [] });
    await actions.exportExcel();
    expect(exportWorkbookFile).toHaveBeenCalledWith(
      {
        sheets: [
          {
            name: 'Sheet1',
            cells: { A1: { value: '=3+4' } },
            rowCount: 200,
            columnWidths: {},
            values: { A1: { display: '7', number: 7 } },
          },
        ],
      },
      expect.any(AbortSignal)
    );
    expect(onExport).toHaveBeenCalledWith(bytes);
    expect(actions.busy()).toBe('');
  });

  it.each([
    'budget.xls',
    'budget.xltm',
    'budget.xlsx.exe',
    'budget.csv',
    'budget',
  ])(
    'rejects unsupported filename %s before reading or decoding',
    async (name) => {
      const { actions } = setup();
      const arrayBuffer = vi.fn(async () => new ArrayBuffer(0));
      await actions.importExcel({ ...file, name, arrayBuffer });
      expect(arrayBuffer).not.toHaveBeenCalled();
      expect(importWorkbookFile).not.toHaveBeenCalled();
      expect(actions.notice()).toContain('.xlsx');
    }
  );

  it('accepts uppercase extensions but rejects oversized files before reading', async () => {
    const { actions } = setup();
    vi.mocked(importWorkbookFile).mockResolvedValue(imported);
    await actions.importExcel({ ...file, name: 'REPORT.XLSX' });
    expect(actions.preview()?.name).toBe('REPORT.XLSX');
    const arrayBuffer = vi.fn(async () => new ArrayBuffer(0));
    await actions.importExcel({
      ...file,
      size: 50 * 1024 * 1024 + 1,
      arrayBuffer,
    });
    expect(arrayBuffer).not.toHaveBeenCalled();
    expect(actions.notice()).toContain('50 MB');
  });

  it.each(['budget.xlsm', 'BUDGET.XLSM'])(
    'previews macro-enabled workbook %s like an .xlsx',
    async (name) => {
      const { actions } = setup();
      vi.mocked(importWorkbookFile).mockResolvedValue({
        ...imported,
        warnings: ['VBA macros are not imported.'],
      });
      await actions.importExcel({ ...file, name });
      expect(importWorkbookFile).toHaveBeenCalled();
      expect(actions.preview()?.name).toBe(name);
      expect(actions.preview()?.data.warnings).toContain(
        'VBA macros are not imported.'
      );
      expect(actions.notice()).toBe('');
    }
  );

  it('replaces an old preview immediately and ignores stale decoder results from superseded requests', async () => {
    const { actions, store } = setup();
    vi.mocked(importWorkbookFile).mockResolvedValueOnce(imported);
    await actions.importExcel(file);
    const first = deferred<WorkbookFileData>();
    const second = deferred<WorkbookFileData>();
    vi.mocked(importWorkbookFile)
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const firstRun = actions.importExcel({ ...file, name: 'first.xlsx' });
    expect(actions.preview()).toBeUndefined();
    await Promise.resolve();
    const firstSignal = vi.mocked(importWorkbookFile).mock.calls[1][1];
    const secondRun = actions.importExcel({ ...file, name: 'second.xlsx' });
    await Promise.resolve();
    expect(firstSignal?.aborted).toBe(true);
    first.resolve(imported);
    await firstRun;
    expect(actions.preview()).toBeUndefined();
    expect(actions.busy()).toContain('Reading');
    second.resolve({
      sheets: [{ ...imported.sheets[0], name: 'Latest' }],
      warnings: [],
    });
    await secondRun;
    expect(actions.preview()?.name).toBe('second.xlsx');
    expect(actions.preview()?.data.sheets[0].name).toBe('Latest');
    expect(actions.busy()).toBe('');
    expect(store.sheets()).toHaveLength(1);
  });

  it('does not start a decoder after a file read was cancelled or edit access was lost', async () => {
    const { actions, setCanEdit, dispose } = setup();
    const reading = deferred<ArrayBuffer>();
    const run = actions.importExcel({
      ...file,
      arrayBuffer: () => reading.promise,
    });
    setCanEdit(false);
    reading.resolve(new ArrayBuffer(10));
    await run;
    expect(importWorkbookFile).not.toHaveBeenCalled();
    expect(actions.preview()).toBeUndefined();
    setCanEdit(true);
    const secondRead = deferred<ArrayBuffer>();
    const secondRun = actions.importExcel({
      ...file,
      arrayBuffer: () => secondRead.promise,
    });
    dispose();
    secondRead.resolve(new ArrayBuffer(10));
    await secondRun;
    expect(importWorkbookFile).not.toHaveBeenCalled();
  });

  it('ignores a parsed workbook if edit permission was revoked while decoding', async () => {
    const { actions, store, setCanEdit } = setup();
    const decoder = deferred<WorkbookFileData>();
    vi.mocked(importWorkbookFile).mockReturnValueOnce(decoder.promise);
    const run = actions.importExcel(file);
    await Promise.resolve();
    setCanEdit(false);
    decoder.resolve(imported);
    await run;
    expect(actions.preview()).toBeUndefined();
    expect(actions.busy()).toBe('');
    expect(store.cells()).toEqual({});
  });

  it('exports the captured snapshot once even if the sheet changes or becomes view only while encoding', async () => {
    const { store, actions, onExport, setCanEdit } = setup();
    store.setCells({ A1: { value: '=3+4' } });
    const encoding = deferred<WorkbookFileExport>();
    // Like the worker transport, take the snapshot when the export starts.
    let request!: Parameters<typeof exportWorkbookFile>[0];
    vi.mocked(exportWorkbookFile).mockImplementationOnce((workbook) => {
      request = structuredClone(workbook);
      return encoding.promise;
    });
    const run = actions.exportExcel();
    store.setCells({ A1: { value: '99' } });
    setCanEdit(false);
    await actions.exportExcel();
    expect(exportWorkbookFile).toHaveBeenCalledOnce();
    expect(request.sheets[0].cells.A1.value).toBe('=3+4');
    expect(request.sheets[0].values?.A1.number).toBe(7);
    const bytes = new Uint8Array([1, 2]);
    encoding.resolve({ bytes, warnings: ['An export limitation'] });
    await run;
    expect(onExport).toHaveBeenCalledExactlyOnceWith(bytes);
    expect(actions.notice()).toBe('An export limitation');
    expect(store.cells().A1.value).toBe('99');
  });

  it('cancels pending exports on disposal and when a new import supersedes them', async () => {
    const { actions, onExport, dispose } = setup();
    const first = deferred<WorkbookFileExport>();
    vi.mocked(exportWorkbookFile).mockReturnValueOnce(first.promise);
    const run = actions.exportExcel();
    const signal = vi.mocked(exportWorkbookFile).mock.calls[0][1];
    vi.mocked(importWorkbookFile).mockResolvedValueOnce(imported);
    await actions.importExcel(file);
    expect(signal?.aborted).toBe(true);
    first.resolve({ bytes: new Uint8Array(), warnings: [] });
    await run;
    expect(onExport).not.toHaveBeenCalled();
    const second = deferred<WorkbookFileExport>();
    vi.mocked(exportWorkbookFile).mockReturnValueOnce(second.promise);
    const secondRun = actions.exportExcel();
    dispose();
    second.resolve({ bytes: new Uint8Array(), warnings: [] });
    await secondRun;
    expect(onExport).not.toHaveBeenCalled();
  });

  it('ignores a decoder that completes after disposal', async () => {
    const { actions, dispose } = setup();
    let resolve!: (data: WorkbookFileData) => void;
    vi.mocked(importWorkbookFile).mockImplementation(
      () =>
        new Promise((done) => {
          resolve = done;
        })
    );
    const processing = actions.importExcel(file);
    await Promise.resolve();
    dispose();
    resolve(imported);
    await processing;
    expect(actions.preview()).toBeUndefined();
  });

  it('edits sheets_core docs incrementally with undo/redo, resolves ACL asset URLs with cleanup revocation, and routes export to backend', async () => {
    const doc = new LoroDoc();
    cleanups.push(() => doc.free());
    const sha = 'd'.repeat(64);
    const blobRef = `doc:${sha}`;

    const meta = doc.getMap(SHEETS_META_CONTAINER);
    meta.set('schema_version', SHEETS_CORE_SCHEMA_VERSION);
    meta.set('main_part', '/xl/workbook.xml');
    meta.set(
      'workbook_content_type',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml'
    );
    meta.set('workbook_raw', '<workbook><sheets/></workbook>');
    meta.set('workbook_sheets_hash', '0'.repeat(64));
    meta.set('formulas_dirty', false);
    doc.getMap(OPC_TYPES_CONTAINER).set('raw', '<Types/>');
    doc.getMap(OPC_ASSETS_CONTAINER).set(
      '/xl/media/image1.png',
      JSON.stringify({
        blob_ref: blobRef,
        sha256: sha,
        content_type: 'image/png',
        byte_len: 16,
      })
    );
    const sheet1 = doc
      .getMap(SHEETS_CONTAINER)
      .setContainer('1', new LoroMap());
    sheet1.set('sheet_id', '1');
    sheet1.set('ooxml_id', 1);
    sheet1.set('name', 'Model');
    sheet1.set('rel_id', 'rId1');
    sheet1.set('part_path', '/xl/worksheets/sheet1.xml');
    sheet1.set(
      'content_type',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml'
    );
    sheet1.set('state', '');
    sheet1.set('is_worksheet', true);
    sheet1.set(
      'raw_xml',
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>'
    );
    sheet1.set('canonical_hash', EMPTY_CELLS_CANONICAL_HASH);
    const cells1 = doc.getMap(CELLS_CONTAINER).setContainer('1', new LoroMap());
    cells1.set('A1', JSON.stringify({ value: { Number: 10 } }));
    doc.getMovableList(SHEET_ORDER_CONTAINER).push('1');
    doc.commit();

    const revoke = vi.fn();
    const fetchAssetObjectUrl = vi.fn(async () => ({
      url: 'blob:https://app.test/asset-1',
      blob: new Blob([new Uint8Array([1, 2, 3])], { type: 'image/png' }),
      revoke,
    }));
    const onExportOffice = vi.fn(async () => {});

    const { store, actions, dispose } = createRoot((dispose) => {
      cleanups.unshift(dispose);
      const store = createSpreadsheetStore({
        documentId: 'doc-xlsx-1',
        canEdit: () => true,
        fetchAssetObjectUrl,
        source: {
          doc: () => doc,
          ready: () => true,
          error: () => undefined,
          status: () => 'connected',
          peers: () => [],
          setSelection: () => {},
        },
      });
      const actions = createWorkbookActions({
        store,
        values: () => ({}),
        calculationReady: () => false,
        commit: () => {},
        onExport: vi.fn(),
        onExportOffice,
      });
      return { store, actions, dispose };
    });

    expect(store.isOfficeWorkbook()).toBe(true);
    expect(store.activeSheet().name).toBe('Model');
    expect(store.cells().A1?.value).toBe('10');

    // Incremental cell edit + formula dirty tracking + undo/redo.
    const beforeRev = store.revision();
    store.setCells({ B2: { value: '=A1*3' } });
    expect(store.cells().B2?.value).toBe('=A1*3');
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(true);
    const diff = store.changesSince(beforeRev);
    expect(diff?.get('1')?.has('B2')).toBe(true);

    expect(store.canUndo()).toBe(true);
    store.undo();
    expect(store.cells().B2).toBeUndefined();
    expect(store.canRedo()).toBe(true);
    store.redo();
    expect(store.cells().B2?.value).toBe('=A1*3');

    // Async ACL asset objectURL fetch resolves reactively and revokes cleanly on disposal.
    expect(store.image(blobRef)).toBeUndefined();
    await vi.waitFor(() =>
      expect(store.image(blobRef)).toBe('blob:https://app.test/asset-1')
    );
    expect(fetchAssetObjectUrl).toHaveBeenCalledOnce();

    // Backend export routes through onExportOffice even while local calculation is not ready.
    await actions.exportExcel();
    expect(onExportOffice).toHaveBeenCalledOnce();
    expect(exportWorkbookFile).not.toHaveBeenCalled();

    dispose();
    expect(revoke).toHaveBeenCalledOnce();
  });

  it('refuses SVG/HTML opcAssets, duplicates sheets in one undo step with emoji-safe names, and disambiguates remote rename collisions (B1, M3, L1)', async () => {
    const doc = new LoroDoc();
    cleanups.push(() => doc.free());
    const svgSha = 'e'.repeat(64);
    const spoofSha = 'f'.repeat(64);
    const svgRef = `doc:${svgSha}`;
    const spoofRef = `doc:${spoofSha}`;

    const meta = doc.getMap(SHEETS_META_CONTAINER);
    meta.set('schema_version', SHEETS_CORE_SCHEMA_VERSION);
    meta.set('main_part', '/xl/workbook.xml');
    meta.set(
      'workbook_content_type',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml'
    );
    meta.set('workbook_raw', '<workbook><sheets/></workbook>');
    meta.set('workbook_sheets_hash', '0'.repeat(64));
    meta.set('formulas_dirty', false);
    doc.getMap(OPC_TYPES_CONTAINER).set('raw', '<Types/>');
    const assets = doc.getMap(OPC_ASSETS_CONTAINER);
    assets.set(
      '/xl/media/bad.svg',
      JSON.stringify({
        blob_ref: svgRef,
        sha256: svgSha,
        content_type: 'image/svg+xml',
        byte_len: 32,
      })
    );
    assets.set(
      '/xl/media/spoof.png',
      JSON.stringify({
        blob_ref: spoofRef,
        sha256: spoofSha,
        content_type: 'image/png',
        byte_len: 32,
      })
    );

    const emojiName = `${'A'.repeat(25)}🚀`;
    const sheet1 = doc
      .getMap(SHEETS_CONTAINER)
      .setContainer('1', new LoroMap());
    sheet1.set('sheet_id', '1');
    sheet1.set('ooxml_id', 1);
    sheet1.set('name', emojiName);
    sheet1.set('rel_id', 'rId1');
    sheet1.set('part_path', '/xl/worksheets/sheet1.xml');
    sheet1.set(
      'content_type',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml'
    );
    sheet1.set('state', '');
    sheet1.set('is_worksheet', true);
    sheet1.set(
      'raw_xml',
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>'
    );
    sheet1.set('canonical_hash', EMPTY_CELLS_CANONICAL_HASH);
    const cells1 = doc.getMap(CELLS_CONTAINER).setContainer('1', new LoroMap());
    cells1.set('A1', JSON.stringify({ value: { Number: 42 } }));
    doc.getMovableList(SHEET_ORDER_CONTAINER).push('1');
    doc.commit();

    const spoofRevoke = vi.fn();
    const fetchAssetObjectUrl = vi.fn(async () => ({
      url: 'blob:https://app.test/spoof',
      blob: new Blob(['<svg/>'], { type: 'application/octet-stream' }),
      revoke: spoofRevoke,
    }));

    const { store, dispose } = createRoot((dispose) => {
      cleanups.unshift(dispose);
      const store = createSpreadsheetStore({
        documentId: 'doc-xlsx-2',
        canEdit: () => true,
        fetchAssetObjectUrl,
        source: {
          doc: () => doc,
          ready: () => true,
          error: () => undefined,
          status: () => 'connected',
          peers: () => [],
          setSelection: () => {},
        },
      });
      return { store, dispose };
    });

    // B1: image/svg+xml descriptor is rejected before fetching.
    expect(store.image(svgRef)).toBeUndefined();
    expect(fetchAssetObjectUrl).not.toHaveBeenCalled();

    // B1: downgraded application/octet-stream fetched blob is revoked and never exposed.
    expect(store.image(spoofRef)).toBeUndefined();
    await vi.waitFor(() => expect(spoofRevoke).toHaveBeenCalledOnce());
    expect(store.image(spoofRef)).toBeUndefined();

    // M3: duplicating an emoji-ending sheet preserves valid UTF-16 length <= 31 with no broken surrogates
    // and reverts completely (sheet + copied cells) in a single undo step.
    const dupId = store.duplicateSheet('1');
    expect(dupId).toBeDefined();
    if (!dupId) throw new Error('expected duplicated sheet id');
    expect(store.sheets()).toHaveLength(2);
    const dupSheet = store.sheets().find((s) => s.id === dupId)!;
    expect(dupSheet.name).toBe(`${'A'.repeat(25)} Copy`);
    expect(dupSheet.name.length).toBeLessThanOrEqual(31);
    store.setActiveSheet(dupId);
    expect(store.cells().A1?.value).toBe('42');

    store.undo();
    expect(store.sheets()).toHaveLength(1);
    expect(store.sheets()[0].id).toBe('1');

    // L1: concurrent remote rename colliding case-insensitively disambiguates live sheet names.
    const secondId = store.addSheet('Budget');
    expect(secondId).toBeDefined();
    if (!secondId) throw new Error('expected added sheet id');
    const secondMap = doc.getMap(SHEETS_CONTAINER).get(secondId) as LoroMap;
    secondMap.set('name', emojiName.toLowerCase());
    doc.commit({ origin: 'remote-peer' });

    const namesAfterCollision = store.sheets().map((s) => s.name);
    expect(new Set(namesAfterCollision.map((n) => n.toLowerCase())).size).toBe(
      2
    );

    dispose();
  });
});
