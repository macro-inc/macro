import { LoroDoc, LoroMap } from 'loro-crdt';
import { afterEach, describe, expect, it } from 'vitest';
import {
  addSheetsCoreSheet,
  applySheetsCoreCellDiff,
  CELLS_CONTAINER,
  coerceUiValueToSheetsCoreValue,
  deleteSheetsCoreSheet,
  EMPTY_CELLS_CANONICAL_HASH,
  insertSheetsCoreImage,
  isSheetsCoreDoc,
  liveSheetsCoreIds,
  OPC_ASSETS_CONTAINER,
  OPC_PARTS_CONTAINER,
  OPC_RELS_CONTAINER,
  OPC_TYPES_CONTAINER,
  parseStoredCellJson,
  readSheetsCoreWorkbook,
  renameSheetsCoreSheet,
  reorderSheetsCoreSheet,
  SHEET_ORDER_CONTAINER,
  SHEETS_CONTAINER,
  SHEETS_CORE_SCHEMA_VERSION,
  SHEETS_META_CONTAINER,
  syncSheetsCoreDrawingMutations,
  writeSheetsCoreCells,
} from './sheets-core-backend';
import { spliceDrawingElementIntoWorksheet } from './sheets-core-xml';

const SAMPLE_SHA = 'b'.repeat(64);
const SECOND_SHA = 'c'.repeat(64);

const STYLES_XML = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="2">
    <font><sz val="11"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><name val="Calibri"/></font>
  </fonts>
  <fills count="3">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/></patternFill></fill>
  </fills>
  <borders count="1"><border/></borders>
  <cellXfs count="3">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="9" fontId="1" fillId="2" borderId="0"/>
    <xf numFmtId="49" fontId="0" fillId="0" borderId="0"/>
  </cellXfs>
</styleSheet>`;

const SHEET1_XML = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <cols><col min="1" max="1" width="20" customWidth="1"/></cols>
  <sheetData>
    <row r="1">
      <c r="A1" s="1"><v>0.25</v></c>
      <c r="B1" s="1"/>
      <c r="C1"><f>A1*2</f><v>0.5</v></c>
    </row>
  </sheetData>
  <mergeCells count="1"><mergeCell ref="D1:E1"/></mergeCells>
  <drawing r:id="rId1"/>
</worksheet>`;

const DRAWING1_XML = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <xdr:oneCellAnchor>
    <xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>
    <xdr:ext cx="1905000" cy="952500"/>
    <xdr:pic>
      <xdr:nvPicPr><xdr:cNvPr id="2" name="Picture 1" descr="Logo"/><xdr:cNvPicPr/></xdr:nvPicPr>
      <xdr:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>
      <xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1905000" cy="952500"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr>
    </xdr:pic>
    <xdr:clientData/>
  </xdr:oneCellAnchor>
</xdr:wsDr>`;

const docs: LoroDoc[] = [];

function createSampleSheetsCoreDoc(options?: { withSecondSheet?: boolean }) {
  const doc = new LoroDoc();
  docs.push(doc);

  const meta = doc.getMap(SHEETS_META_CONTAINER);
  meta.set('schema_version', SHEETS_CORE_SCHEMA_VERSION);
  meta.set('main_part', '/xl/workbook.xml');
  meta.set(
    'workbook_content_type',
    'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml'
  );
  meta.set(
    'workbook_raw',
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Summary" sheetId="1" r:id="rId1"/></sheets></workbook>'
  );
  meta.set('workbook_sheets_hash', '0'.repeat(64));
  meta.set('strict_ooxml', false);
  meta.set('formulas_dirty', false);

  doc
    .getMap(OPC_TYPES_CONTAINER)
    .set(
      'raw',
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>'
    );

  const parts = doc.getMap(OPC_PARTS_CONTAINER);
  const stylesPart = parts.setContainer('/xl/styles.xml', new LoroMap());
  stylesPart.set('raw', STYLES_XML);
  stylesPart.set(
    'content_type',
    'application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml'
  );
  const drawingPart = parts.setContainer(
    '/xl/drawings/drawing1.xml',
    new LoroMap()
  );
  drawingPart.set('raw', DRAWING1_XML);
  drawingPart.set(
    'content_type',
    'application/vnd.openxmlformats-officedocument.drawing+xml'
  );

  const rels = doc.getMap(OPC_RELS_CONTAINER);
  const wbRels = rels.setContainer(
    '/xl/_rels/workbook.xml.rels',
    new LoroMap()
  );
  const wbEntries = wbRels.setContainer('entries', new LoroMap());
  wbEntries.set(
    'rId1',
    JSON.stringify({
      id: 'rId1',
      rel_type:
        'http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet',
      target: { Internal: 'worksheets/sheet1.xml' },
    })
  );
  wbEntries.set(
    'rId2',
    JSON.stringify({
      id: 'rId2',
      rel_type:
        'http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles',
      target: { Internal: 'styles.xml' },
    })
  );

  const sheetRels = rels.setContainer(
    '/xl/worksheets/_rels/sheet1.xml.rels',
    new LoroMap()
  );
  const sheetEntries = sheetRels.setContainer('entries', new LoroMap());
  sheetEntries.set(
    'rId1',
    JSON.stringify({
      id: 'rId1',
      rel_type:
        'http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing',
      target: { Internal: '../drawings/drawing1.xml' },
    })
  );

  const drawingRels = rels.setContainer(
    '/xl/drawings/_rels/drawing1.xml.rels',
    new LoroMap()
  );
  const drawingEntries = drawingRels.setContainer('entries', new LoroMap());
  drawingEntries.set(
    'rId1',
    JSON.stringify({
      id: 'rId1',
      rel_type:
        'http://schemas.openxmlformats.org/officeDocument/2006/relationships/image',
      target: { Internal: '../media/image1.png' },
    })
  );

  doc.getMap(OPC_ASSETS_CONTAINER).set(
    '/xl/media/image1.png',
    JSON.stringify({
      blob_ref: `doc:${SAMPLE_SHA}`,
      sha256: SAMPLE_SHA,
      content_type: 'image/png',
      byte_len: 42,
    })
  );

  const sheets = doc.getMap(SHEETS_CONTAINER);
  const sheet1 = sheets.setContainer('1', new LoroMap());
  sheet1.set('sheet_id', '1');
  sheet1.set('ooxml_id', 1);
  sheet1.set('name', 'Summary');
  sheet1.set('rel_id', 'rId1');
  sheet1.set('part_path', '/xl/worksheets/sheet1.xml');
  sheet1.set(
    'content_type',
    'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml'
  );
  sheet1.set('state', '');
  sheet1.set('is_worksheet', true);
  sheet1.set('raw_xml', SHEET1_XML);
  sheet1.set('canonical_hash', EMPTY_CELLS_CANONICAL_HASH);

  const cellsRoot = doc.getMap(CELLS_CONTAINER);
  const cells1 = cellsRoot.setContainer('1', new LoroMap());
  cells1.set('A1', JSON.stringify({ value: { Number: 0.25 }, style_idx: 1 }));
  cells1.set(
    'C1',
    JSON.stringify({
      value: { Formula: { expression: 'A1*2', cached: { Number: 0.5 } } },
    })
  );
  cells1.set('A2', JSON.stringify({ value: { Text: '00123' } }));

  const order = doc.getMovableList(SHEET_ORDER_CONTAINER);
  order.push('1');

  if (options?.withSecondSheet) {
    wbEntries.set(
      'rId3',
      JSON.stringify({
        id: 'rId3',
        rel_type:
          'http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet',
        target: { Internal: 'worksheets/sheet2.xml' },
      })
    );
    const sheet2 = sheets.setContainer('1~2', new LoroMap());
    sheet2.set('sheet_id', '1~2');
    sheet2.set('ooxml_id', 2);
    sheet2.set('name', 'Data');
    sheet2.set('rel_id', 'rId3');
    sheet2.set('part_path', '/xl/worksheets/sheet2.xml');
    sheet2.set(
      'content_type',
      'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml'
    );
    sheet2.set('state', '');
    sheet2.set('is_worksheet', true);
    sheet2.set(
      'raw_xml',
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData/></worksheet>'
    );
    sheet2.set('canonical_hash', EMPTY_CELLS_CANONICAL_HASH);
    cellsRoot.setContainer('1~2', new LoroMap());
    order.push('1~2');
  }

  doc.commit();
  return doc;
}

afterEach(() => {
  for (const doc of docs.splice(0)) doc.free();
});

describe('sheets_core hydration and cell editing', () => {
  it('hydrates styles, column widths, merges, drawings with opcAssets BlobRef, and live cells', () => {
    const doc = createSampleSheetsCoreDoc({ withSecondSheet: true });
    expect(isSheetsCoreDoc(doc)).toBe(true);

    const { sheets, cache } = readSheetsCoreWorkbook(doc);
    expect(sheets.map((s) => ({ id: s.id, name: s.name }))).toEqual([
      { id: '1', name: 'Summary' },
      { id: '1~2', name: 'Data' },
    ]);

    const summary = sheets[0];
    expect(summary.cells.A1).toMatchObject({
      value: '0.25',
      bold: true,
      fillColor: '#FFFF00',
      format: 'percent',
    });
    // Styled empty cell from raw_xml keeps its visual style.
    expect(summary.cells.B1).toMatchObject({
      value: '',
      bold: true,
      fillColor: '#FFFF00',
    });
    expect(summary.cells.C1?.value).toBe('=A1*2');
    // Leading-zero text gets literal escape prefix so IronCalc preserves it as text.
    expect(summary.cells.A2?.value).toBe("'00123");
    expect(summary.layout.columnWidths[0]).toBe(145);
    expect(summary.metadata?.merges).toEqual(['D1:E1']);
    expect(summary.metadata?.drawings).toEqual([
      expect.objectContaining({
        type: 'image',
        name: 'Picture 1',
        description: 'Logo',
        image: `doc:${SAMPLE_SHA}`,
        width: 200,
        height: 100,
      }),
    ]);
    expect(cache.assetsByBlobRef.get(`doc:${SAMPLE_SHA}`)?.content_type).toBe(
      'image/png'
    );
  });

  it('coerces values cleanly, preserves style_idx, deletes on clear, and tracks formulas_dirty', () => {
    const doc = createSampleSheetsCoreDoc();
    const { cache } = readSheetsCoreWorkbook(doc);

    // Non-formula edit preserves style_idx and leaves formulas_dirty false.
    writeSheetsCoreCells(
      doc,
      '1',
      {
        A1: { value: '50%' },
        B1: { value: '42' },
        A3: { value: 'TRUE' },
        A4: { value: '#REF!' },
        A5: { value: "'00456" },
      },
      cache
    );

    const cells1 = doc.getMap(CELLS_CONTAINER).get('1') as LoroMap;
    expect(parseStoredCellJson(cells1.get('A1'))).toEqual({
      value: { Number: 0.5 },
      style_idx: 1,
    });
    // B1 was originally styled-empty in raw_xml (s="1") -> style_idx preserved!
    expect(parseStoredCellJson(cells1.get('B1'))).toEqual({
      value: { Number: 42 },
      style_idx: 1,
    });
    expect(parseStoredCellJson(cells1.get('A3'))).toEqual({
      value: { Bool: true },
    });
    expect(parseStoredCellJson(cells1.get('A4'))).toEqual({
      value: { Error: '#REF!' },
    });
    expect(parseStoredCellJson(cells1.get('A5'))).toEqual({
      value: { Text: '00456' },
    });
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(false);

    // Clearing a non-formula cell deletes the key without setting formulas_dirty.
    writeSheetsCoreCells(doc, '1', { A5: null }, cache);
    expect(cells1.get('A5')).toBeUndefined();
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(false);

    // Writing a formula strips leading '=' and sets formulas_dirty = true.
    writeSheetsCoreCells(doc, '1', { D2: { value: '=SUM(A1:B1)' } }, cache);
    expect(parseStoredCellJson(cells1.get('D2'))).toEqual({
      value: { Formula: { expression: 'SUM(A1:B1)', cached: null } },
    });
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(true);

    // Clearing a formula cell also sets formulas_dirty = true.
    doc.getMap(SHEETS_META_CONTAINER).set('formulas_dirty', false);
    doc.commit();
    writeSheetsCoreCells(doc, '1', { C1: { value: '' } }, cache);
    expect(cells1.get('C1')).toBeUndefined();
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(true);
  });

  it('applies incremental cell diffs in place and coerces edge values deterministically', () => {
    const doc = createSampleSheetsCoreDoc();
    const { sheets, cache } = readSheetsCoreWorkbook(doc);

    expect(
      applySheetsCoreCellDiff(
        cache,
        sheets[0],
        'E5',
        JSON.stringify({ value: { Number: 99 }, style_idx: 1 })
      )
    ).toBe(true);
    expect(sheets[0].cells.E5).toMatchObject({ value: '99', bold: true });

    expect(applySheetsCoreCellDiff(cache, sheets[0], 'E5', undefined)).toBe(
      true
    );
    expect(sheets[0].cells.E5).toBeUndefined();

    expect(coerceUiValueToSheetsCoreValue('-0')).toEqual({ Number: 0 });
    expect(
      coerceUiValueToSheetsCoreValue('=1+1', { isTextFormatted: true })
    ).toEqual({ Text: '=1+1' });
  });
});

describe('sheets_core sheet lifecycle invariants', () => {
  it('validates rename rules, reorders sheetOrder, adds full 10-key sheets, and cleans up on delete', () => {
    const doc = createSampleSheetsCoreDoc();

    // Cannot delete last remaining sheet.
    expect(() => deleteSheetsCoreSheet(doc, '1')).toThrow(
      /at least one sheet/i
    );

    // Add sheet mirrors sheets_core/src/edit.rs.
    const addedId = addSheetsCoreSheet(doc, 'Budget');
    expect(liveSheetsCoreIds(doc)).toEqual(['1', addedId]);

    const addedEntry = doc.getMap(SHEETS_CONTAINER).get(addedId) as LoroMap;
    expect(addedEntry.get('sheet_id')).toBe(addedId);
    expect(typeof addedEntry.get('ooxml_id')).toBe('number');
    expect(addedEntry.get('name')).toBe('Budget');
    expect(addedEntry.get('part_path')).toMatch(
      /^\/xl\/worksheets\/sheet_\d+\.xml$/
    );
    expect(addedEntry.get('content_type')).toBe(
      'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml'
    );
    expect(addedEntry.get('state')).toBe('');
    expect(addedEntry.get('is_worksheet')).toBe(true);
    expect(addedEntry.get('canonical_hash')).toBe(EMPTY_CELLS_CANONICAL_HASH);
    expect(String(addedEntry.get('raw_xml'))).toContain('<sheetData/>');

    const addedRelId = String(addedEntry.get('rel_id'));
    const wbRelsEntries = (
      doc
        .getMap(OPC_RELS_CONTAINER)
        .get('/xl/_rels/workbook.xml.rels') as LoroMap
    ).get('entries') as LoroMap;
    const relJson = JSON.parse(String(wbRelsEntries.get(addedRelId)));
    expect(relJson.id).toBe(addedRelId);
    expect(relJson.target.Internal).toMatch(/^worksheets\/sheet_\d+\.xml$/);

    // Rename validation (case-insensitive duplicates and forbidden Excel chars rejected).
    expect(() => renameSheetsCoreSheet(doc, addedId, 'summary')).toThrow(
      /already exists/i
    );
    expect(() => renameSheetsCoreSheet(doc, addedId, 'Bad:Name')).toThrow();
    expect(() => renameSheetsCoreSheet(doc, addedId, 'a'.repeat(32))).toThrow();
    renameSheetsCoreSheet(doc, addedId, 'Q4 Forecast');
    expect(addedEntry.get('name')).toBe('Q4 Forecast');

    // Reorder via LoroMovableList.move.
    reorderSheetsCoreSheet(doc, addedId, 0);
    expect(liveSheetsCoreIds(doc)).toEqual([addedId, '1']);

    // Deleting sheet1 (which has formula C1) removes sheet, cells, order, wb rel, sheet rels, and marks formulas_dirty.
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(false);
    deleteSheetsCoreSheet(doc, '1');
    expect(liveSheetsCoreIds(doc)).toEqual([addedId]);
    expect(doc.getMap(SHEETS_CONTAINER).get('1')).toBeUndefined();
    expect(doc.getMap(CELLS_CONTAINER).get('1')).toBeUndefined();
    expect(wbRelsEntries.get('rId1')).toBeUndefined();
    expect(
      doc.getMap(OPC_RELS_CONTAINER).get('/xl/worksheets/_rels/sheet1.xml.rels')
    ).toBeUndefined();
    expect(doc.getMap(SHEETS_META_CONTAINER).get('formulas_dirty')).toBe(true);
  });
});

describe('sheets_core embedded image insertion and drawing mutations', () => {
  it('stores AssetDescriptor in opcAssets with zero base64, wires drawing XML/rels, and survives re-hydration', () => {
    const doc = createSampleSheetsCoreDoc({ withSecondSheet: true });

    // Insert image onto sheet '1~2' which starts with NO drawing part and NO xmlns:r.
    const mediaPath = insertSheetsCoreImage(doc, {
      sheetId: '1~2',
      asset: {
        blob_ref: `doc:${SECOND_SHA}`,
        sha256: SECOND_SHA,
        content_type: 'image/png',
        byte_len: 128,
      },
      from: { row: 3, column: 2, x: 4, y: 6 },
      width: 300,
      height: 150,
      name: 'Chart Snap',
      description: 'Revenue chart',
    });

    expect(mediaPath).toBe(`/xl/media/image_${SECOND_SHA.slice(0, 12)}.png`);
    // Verify ZERO base64 data URLs exist anywhere in the Loro document.
    expect(JSON.stringify(doc.toJSON())).not.toContain('data:image/');

    const sheet2 = doc.getMap(SHEETS_CONTAINER).get('1~2') as LoroMap;
    const sheet2Xml = String(sheet2.get('raw_xml'));
    expect(sheet2Xml).toContain('xmlns:r=');
    expect(sheet2Xml).toMatch(/<drawing r:id="rId\d+"\/>/);

    // Re-hydrating immediately yields the inserted image drawing pointing to `doc:<sha256>`.
    const hydrated = readSheetsCoreWorkbook(doc);
    const hydratedSheet2 = hydrated.sheets.find((s) => s.id === '1~2')!;
    expect(hydratedSheet2.metadata?.drawings).toEqual([
      expect.objectContaining({
        type: 'image',
        name: 'Chart Snap',
        description: 'Revenue chart',
        image: `doc:${SECOND_SHA}`,
        from: { row: 3, column: 2, x: 4, y: 6 },
        width: 300,
        height: 150,
      }),
    ]);

    // Move and then delete the drawing cleanly via syncSheetsCoreDrawingMutations.
    const originalDrawings = hydratedSheet2.metadata!.drawings!;
    expect(
      syncSheetsCoreDrawingMutations(doc, '1~2', originalDrawings, [
        {
          ...originalDrawings[0],
          from: { row: 5, column: 4, x: 0, y: 0 },
          width: 400,
          height: 200,
        },
      ])
    ).toBe(true);
    const moved = readSheetsCoreWorkbook(doc).sheets.find(
      (s) => s.id === '1~2'
    )!;
    expect(moved.metadata?.drawings?.[0]).toMatchObject({
      from: { row: 5, column: 4, x: 0, y: 0 },
      width: 400,
      height: 200,
    });

    expect(
      syncSheetsCoreDrawingMutations(doc, '1~2', moved.metadata!.drawings!, [])
    ).toBe(true);
    const afterDelete = readSheetsCoreWorkbook(doc).sheets.find(
      (s) => s.id === '1~2'
    )!;
    expect(afterDelete.metadata?.drawings).toBeUndefined();
  });

  it('splices <drawing> at worksheet root depth and handles prefixed, self-closing, and default-ns wsDr XML (H1)', () => {
    const nestedExtLstXml =
      '<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView><extLst><ext uri="{1}"/></extLst></sheetView></sheetViews><sheetData/></worksheet>';
    const splicedNested = spliceDrawingElementIntoWorksheet(
      nestedExtLstXml,
      'rId9',
      false
    );
    expect(splicedNested).toContain(
      '<sheetData/><drawing r:id="rId9"/></worksheet>'
    );
    expect(splicedNested).not.toContain('<drawing r:id="rId9"/><extLst>');

    const prefixedXml =
      '<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData/><x:extLst/></x:worksheet>';
    const splicedPrefixed = spliceDrawingElementIntoWorksheet(
      prefixedXml,
      'rId7',
      false
    );
    expect(splicedPrefixed).toContain(
      'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"'
    );
    expect(splicedPrefixed).toContain(
      '<x:sheetData/><x:drawing r:id="rId7"/><x:extLst/>'
    );

    const selfClosingXml =
      '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>';
    const splicedSelfClosing = spliceDrawingElementIntoWorksheet(
      selfClosingXml,
      'rId3',
      false
    );
    expect(splicedSelfClosing).toBe(
      '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><drawing r:id="rId3"/></worksheet>'
    );

    // Inserting into a default-namespace `<wsDr xmlns="...">` produces valid XML that re-hydrates.
    const doc = createSampleSheetsCoreDoc();
    const parts = doc.getMap(OPC_PARTS_CONTAINER);
    const drawingPart = parts.get('/xl/drawings/drawing1.xml') as LoroMap;
    drawingPart.set(
      'raw',
      '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><wsDr xmlns="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing"/>'
    );
    doc.commit();

    insertSheetsCoreImage(doc, {
      sheetId: '1',
      asset: {
        blob_ref: `doc:${SECOND_SHA}`,
        sha256: SECOND_SHA,
        content_type: 'image/png',
        byte_len: 128,
      },
      from: { row: 1, column: 1, x: 0, y: 0 },
      width: 120,
      height: 80,
      name: 'DefaultNsPic',
    });

    const hydrated = readSheetsCoreWorkbook(doc).sheets.find(
      (s) => s.id === '1'
    )!;
    expect(hydrated.metadata?.drawings).toEqual([
      expect.objectContaining({
        type: 'image',
        name: 'DefaultNsPic',
        image: `doc:${SECOND_SHA}`,
      }),
    ]);
  });

  it('uses collision-resistant CRDT IDs so concurrent peers adding sheets and images merge losslessly (H2)', () => {
    const base = createSampleSheetsCoreDoc();
    const snap = base.export({ mode: 'snapshot' });
    const peerA = LoroDoc.fromSnapshot(snap);
    const peerB = LoroDoc.fromSnapshot(snap);
    docs.push(peerA, peerB);

    const sheetA = addSheetsCoreSheet(peerA, 'PeerA');
    writeSheetsCoreCells(peerA, sheetA, { A1: { value: 'from-A' } });
    const shaA = '1'.repeat(64);
    insertSheetsCoreImage(peerA, {
      sheetId: sheetA,
      asset: {
        blob_ref: `doc:${shaA}`,
        sha256: shaA,
        content_type: 'image/png',
        byte_len: 100,
      },
      from: { row: 0, column: 0, x: 0, y: 0 },
      width: 100,
      height: 50,
      name: 'PicA',
    });

    const sheetB = addSheetsCoreSheet(peerB, 'PeerB');
    writeSheetsCoreCells(peerB, sheetB, { A1: { value: 'from-B' } });
    const shaB = '2'.repeat(64);
    insertSheetsCoreImage(peerB, {
      sheetId: sheetB,
      asset: {
        blob_ref: `doc:${shaB}`,
        sha256: shaB,
        content_type: 'image/jpeg',
        byte_len: 200,
      },
      from: { row: 2, column: 2, x: 0, y: 0 },
      width: 150,
      height: 75,
      name: 'PicB',
    });

    expect(sheetA).not.toBe(sheetB);

    const updateA = peerA.export({ mode: 'update' });
    const updateB = peerB.export({ mode: 'update' });
    peerA.import(updateB);
    peerB.import(updateA);

    const merged = readSheetsCoreWorkbook(peerA);
    const names = merged.sheets.map((s) => s.name);
    expect(names).toContain('PeerA');
    expect(names).toContain('PeerB');

    const mergedA = merged.sheets.find((s) => s.name === 'PeerA')!;
    const mergedB = merged.sheets.find((s) => s.name === 'PeerB')!;
    expect(mergedA.cells.A1?.value).toBe('from-A');
    expect(mergedB.cells.A1?.value).toBe('from-B');
    expect(mergedA.metadata?.drawings?.[0]).toMatchObject({
      type: 'image',
      image: `doc:${shaA}`,
    });
    expect(mergedB.metadata?.drawings?.[0]).toMatchObject({
      type: 'image',
      image: `doc:${shaB}`,
    });
  });

  it('reverses the +1462 serial offset when writing date-formatted cells in date1904 workbooks (H3)', () => {
    const doc = createSampleSheetsCoreDoc();
    doc
      .getMap(SHEETS_META_CONTAINER)
      .set(
        'workbook_raw',
        '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><workbookPr date1904="1"/><sheets/></workbook>'
      );
    const parts = doc.getMap(OPC_PARTS_CONTAINER);
    const stylesPart = parts.get('/xl/styles.xml') as LoroMap;
    stylesPart.set(
      'raw',
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>
  <fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
  <borders count="1"><border/></borders>
  <cellXfs count="2">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
    <xf numFmtId="14" fontId="0" fillId="0" borderId="0"/>
  </cellXfs>
</styleSheet>`
    );
    const cells1 = doc.getMap(CELLS_CONTAINER).get('1') as LoroMap;
    cells1.set('A1', JSON.stringify({ value: { Number: 100 }, style_idx: 1 }));
    doc.commit();

    const firstRead = readSheetsCoreWorkbook(doc);
    expect(firstRead.cache.date1904).toBe(true);
    expect(firstRead.sheets[0].cells.A1?.value).toBe('1562');

    // Re-writing the displayed 1900 serial preserves the exact 1904 serial (100), not 1562.
    writeSheetsCoreCells(doc, '1', { A1: { value: '1562' } }, firstRead.cache);
    expect(parseStoredCellJson(cells1.get('A1'))?.value).toEqual({
      Number: 100,
    });
    expect(readSheetsCoreWorkbook(doc).sheets[0].cells.A1?.value).toBe('1562');

    // Editing to a new date shifts cleanly by -1462.
    writeSheetsCoreCells(doc, '1', { A1: { value: '1600' } }, firstRead.cache);
    expect(parseStoredCellJson(cells1.get('A1'))?.value).toEqual({
      Number: 138,
    });
  });

  it('updates both <xdr:ext> and <a:xfrm><a:ext> on resize and <xdr:pos> on absoluteAnchor moves (M2)', () => {
    const doc = createSampleSheetsCoreDoc();
    const parts = doc.getMap(OPC_PARTS_CONTAINER);
    const drawingPart = parts.get('/xl/drawings/drawing1.xml') as LoroMap;
    drawingPart.set(
      'raw',
      `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <xdr:absoluteAnchor>
    <xdr:pos x="952500" y="190500"/>
    <xdr:ext cx="1905000" cy="952500"/>
    <xdr:pic>
      <xdr:nvPicPr>
        <xdr:cNvPr id="2" name="AbsPic"/>
        <xdr:cNvPicPr/>
      </xdr:nvPicPr>
      <xdr:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>
      <xdr:spPr>
        <a:xfrm><a:off x="0" y="0"/><a:ext cx="1905000" cy="952500"/></a:xfrm>
        <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
        <a:extLst><a:ext uri="{KEEP-ME}"/></a:extLst>
      </xdr:spPr>
    </xdr:pic>
    <xdr:clientData/>
  </xdr:absoluteAnchor>
</xdr:wsDr>`
    );
    doc.commit();

    const initial = readSheetsCoreWorkbook(doc).sheets[0];
    const orig = initial.metadata!.drawings![0];
    expect(orig.type).toBe('image');

    expect(
      syncSheetsCoreDrawingMutations(
        doc,
        '1',
        [orig],
        [
          {
            ...orig,
            from: { row: 2, column: 2, x: 10, y: 5 },
            width: 320,
            height: 160,
          },
        ],
        {
          layout: initial.layout,
          rowHeights: initial.metadata?.rowHeights,
        }
      )
    ).toBe(true);

    const updatedRaw = String(drawingPart.get('raw'));
    const cxExpected = String(320 * 9525);
    const cyExpected = String(160 * 9525);
    expect(updatedRaw).toContain(
      `<xdr:ext cx="${cxExpected}" cy="${cyExpected}"/>`
    );
    expect(updatedRaw).toContain(
      `<a:ext cx="${cxExpected}" cy="${cyExpected}"/>`
    );
    expect(updatedRaw).toContain('<a:ext uri="{KEEP-ME}"/>');
    expect(updatedRaw).not.toContain('x="952500" y="190500"');

    const reloaded = readSheetsCoreWorkbook(doc).sheets[0];
    expect(reloaded.metadata?.drawings?.[0]).toMatchObject({
      from: { row: 2, column: 2, x: 10, y: 5 },
      width: 320,
      height: 160,
    });
  });
});
