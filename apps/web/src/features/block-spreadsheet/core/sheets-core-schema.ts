import { type LoroDoc, LoroMap } from 'loro-crdt';
import type {
  SpreadsheetCell,
  SpreadsheetCellStyle,
} from './spreadsheet-document';
import type { XlsxArchive } from './xlsx-archive';
import type { XlsxStylesheet } from './xlsx-stylesheet';

/** Schema version written into `sheetsMeta.schema_version` by `sheets_core`. */
export const SHEETS_CORE_SCHEMA_VERSION = 1;

export const SHEETS_META_CONTAINER = 'sheetsMeta';
export const OPC_PARTS_CONTAINER = 'opcParts';
export const OPC_TYPES_CONTAINER = 'opcTypes';
export const OPC_RELS_CONTAINER = 'opcRels';
export const OPC_ASSETS_CONTAINER = 'opcAssets';
export const SHEET_ORDER_CONTAINER = 'sheetOrder';
export const SHEETS_CONTAINER = 'sheets';
export const CELLS_CONTAINER = 'cells';

export const SML_NS =
  'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
export const SML_NS_STRICT = 'http://purl.oclc.org/ooxml/spreadsheetml/main';
export const REL_NS =
  'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
export const REL_NS_STRICT =
  'http://purl.oclc.org/ooxml/officeDocument/relationships';
export const RELS_PACKAGE_NS =
  'http://schemas.openxmlformats.org/package/2006/relationships';
export const XDR_NS =
  'http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing';
export const DRAWING_NS =
  'http://schemas.openxmlformats.org/drawingml/2006/main';

export const WORKSHEET_CONTENT_TYPE =
  'application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml';
export const WORKSHEET_REL_TYPE = `${REL_NS}/worksheet`;
export const WORKSHEET_REL_TYPE_STRICT = `${REL_NS_STRICT}/worksheet`;
export const DRAWING_CONTENT_TYPE =
  'application/vnd.openxmlformats-officedocument.drawing+xml';
export const DRAWING_REL_TYPE = `${REL_NS}/drawing`;
export const DRAWING_REL_TYPE_STRICT = `${REL_NS_STRICT}/drawing`;
export const IMAGE_REL_TYPE = `${REL_NS}/image`;
export const IMAGE_REL_TYPE_STRICT = `${REL_NS_STRICT}/image`;

export const MIN_OOXML_SHEET_ID = 1;
export const MAX_OOXML_SHEET_ID = 2_147_483_647;
const MAX_SHEET_NAME_CHARS = 31;

/**
 * SHA-256 of `canonical_sheet_cells_bytes(&BTreeMap::new())` (8 zero bytes),
 * matching `crates/office/sheets/core/src/schema.rs:155-175`.
 */
export const EMPTY_CELLS_CANONICAL_HASH =
  'af5570f5a1810b7af78caf4bc70a660f0df51e42baf91d4de5b2328de0e83dfc';

export const MAIN_NAMESPACES = new Set([SML_NS, '', SML_NS_STRICT]);

const KNOWN_ERRORS = new Set([
  '#NULL!',
  '#DIV/0!',
  '#VALUE!',
  '#REF!',
  '#NAME?',
  '#NUM!',
  '#N/A',
  '#GETTING_DATA',
  '#SPILL!',
  '#CALC!',
]);

const NUMERIC_INPUT = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i;
const PERCENT_INPUT = /^([+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?)%$/i;

export const RULE_ELEMENTS = new Set([
  'conditionalFormatting',
  'cfRule',
  'cfvo',
  'color',
  'iconSet',
  'dataBar',
  'formula',
  'dataValidation',
  'formula1',
  'formula2',
  'f',
  'sqref',
  'dxf',
  'font',
  'b',
  'i',
  'strike',
  'u',
  'numFmt',
  'fill',
  'patternFill',
  'fgColor',
  'bgColor',
  'gradientFill',
  'stop',
  'border',
]);

export const textEncoder = new TextEncoder();

export type SheetsCoreCachedValue =
  | { Number: number }
  | { Text: string }
  | { Bool: boolean }
  | { Error: string };

export type SheetsCoreCellValue =
  | 'Empty'
  | { Number: number }
  | { Text: string }
  | { Bool: boolean }
  | { Error: string }
  | {
      Formula: {
        expression: string;
        cached: SheetsCoreCachedValue | null;
      };
    };

export type SheetsCoreStoredCell = {
  value: SheetsCoreCellValue;
  style_idx?: number;
};

export type SheetsCoreAssetDescriptor = {
  blob_ref: string;
  sha256: string;
  content_type: string;
  byte_len: number;
};

export type SheetsCoreRelationship = {
  id: string;
  rel_type: string;
  target: { Internal: string } | { External: string };
};

export type SheetsCoreHydrationCache = {
  styles: XlsxStylesheet;
  theme: (string | undefined)[];
  date1904: boolean;
  assetsByPartPath: Map<string, SheetsCoreAssetDescriptor>;
  assetsByBlobRef: Map<string, SheetsCoreAssetDescriptor>;
  /** Original `s="..."` style index per cell from `raw_xml`, preserving styles on empty cells. */
  originalStylesBySheet: Map<string, Map<string, number>>;
};

export function isSheetsCoreDoc(doc: LoroDoc): boolean {
  return doc.getMap(SHEETS_META_CONTAINER).get('schema_version') !== undefined;
}

export function asLoroMap(value: unknown): LoroMap | undefined {
  return value instanceof LoroMap ? value : undefined;
}

export function readString(map: LoroMap, key: string): string | undefined {
  const value = map.get(key);
  return typeof value === 'string' ? value : undefined;
}

export function readNumber(map: LoroMap, key: string): number | undefined {
  const value = map.get(key);
  return typeof value === 'number' && Number.isFinite(value)
    ? value
    : undefined;
}

export function readBool(
  map: LoroMap,
  key: string,
  fallback: boolean
): boolean {
  const value = map.get(key);
  return typeof value === 'boolean' ? value : fallback;
}

export function normalizeOpcPath(path: string): string {
  const stripped = path.startsWith('/') ? path : `/${path}`;
  return stripped.toLowerCase();
}

export function stripLeadingSlash(path: string): string {
  return path.startsWith('/') ? path.slice(1) : path;
}

export function findOpcMapKey(
  map: LoroMap,
  targetPartPath: string
): string | undefined {
  const target = normalizeOpcPath(targetPartPath);
  const keys = map.keys().sort();
  return keys.find((key) => normalizeOpcPath(key) === target);
}

export function relsPartPathFor(partPath: string): string {
  const normalized = partPath.startsWith('/') ? partPath : `/${partPath}`;
  const lastSlash = normalized.lastIndexOf('/');
  const dir = lastSlash <= 0 ? '' : normalized.slice(0, lastSlash);
  const file = normalized.slice(lastSlash + 1);
  return `${dir}/_rels/${file}.rels`;
}

export function partDirectory(partPath: string): string {
  const normalized = partPath.startsWith('/') ? partPath : `/${partPath}`;
  const lastSlash = normalized.lastIndexOf('/');
  return lastSlash <= 0 ? '' : normalized.slice(0, lastSlash);
}

export function relativeOpcTarget(
  sourcePartPath: string,
  targetPartPath: string
): string {
  const sourceParts = partDirectory(sourcePartPath).split('/').filter(Boolean);
  const targetParts = stripLeadingSlash(targetPartPath)
    .split('/')
    .filter(Boolean);

  let common = 0;
  while (
    common < sourceParts.length &&
    common < targetParts.length &&
    sourceParts[common].toLowerCase() === targetParts[common].toLowerCase()
  ) {
    common++;
  }

  const ups = new Array(sourceParts.length - common).fill('..');
  return [...ups, ...targetParts.slice(common)].join('/');
}

export function escapeXmlAttr(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

export function blankWorksheetXml(strictOoxml: boolean): string {
  const ns = strictOoxml ? SML_NS_STRICT : SML_NS;
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="${ns}"><sheetData/></worksheet>`;
}

export function isFormulaValue(
  value: SheetsCoreCellValue | undefined
): boolean {
  return (
    typeof value === 'object' &&
    value !== null &&
    'Formula' in value &&
    typeof value.Formula === 'object'
  );
}

export function parseStoredCellJson(
  raw: unknown
): SheetsCoreStoredCell | undefined {
  if (typeof raw !== 'string' || !raw) return undefined;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || !('value' in parsed)) {
      return undefined;
    }
    const candidate = parsed as { value: unknown; style_idx?: unknown };
    const styleIdx =
      typeof candidate.style_idx === 'number' &&
      Number.isInteger(candidate.style_idx) &&
      candidate.style_idx >= 0
        ? candidate.style_idx
        : undefined;
    const value = candidate.value;
    if (value === 'Empty') {
      return {
        value: 'Empty',
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    if (!value || typeof value !== 'object') return undefined;
    if ('Number' in value && typeof value.Number === 'number') {
      return {
        value: { Number: value.Number },
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    if ('Text' in value && typeof value.Text === 'string') {
      return {
        value: { Text: value.Text },
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    if ('Bool' in value && typeof value.Bool === 'boolean') {
      return {
        value: { Bool: value.Bool },
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    if ('Error' in value && typeof value.Error === 'string') {
      return {
        value: { Error: value.Error },
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    if (
      'Formula' in value &&
      typeof value.Formula === 'object' &&
      value.Formula !== null &&
      'expression' in value.Formula &&
      typeof value.Formula.expression === 'string'
    ) {
      const cached =
        'cached' in value.Formula
          ? (value.Formula.cached as SheetsCoreCachedValue | null)
          : null;
      return {
        value: {
          Formula: {
            expression: value.Formula.expression,
            cached: cached ?? null,
          },
        },
        ...(styleIdx !== undefined && { style_idx: styleIdx }),
      };
    }
    return undefined;
  } catch {
    return undefined;
  }
}

export function parseAssetDescriptorJson(
  raw: unknown
): SheetsCoreAssetDescriptor | undefined {
  if (typeof raw !== 'string' || !raw) return undefined;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return undefined;
    const obj = parsed as Record<string, unknown>;
    if (
      typeof obj.blob_ref !== 'string' ||
      typeof obj.sha256 !== 'string' ||
      typeof obj.content_type !== 'string' ||
      typeof obj.byte_len !== 'number'
    ) {
      return undefined;
    }
    return {
      blob_ref: obj.blob_ref,
      sha256: obj.sha256,
      content_type: obj.content_type,
      byte_len: obj.byte_len,
    };
  } catch {
    return undefined;
  }
}

export function parseRelationshipJson(
  raw: unknown
): SheetsCoreRelationship | undefined {
  if (typeof raw !== 'string' || !raw) return undefined;
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object') return undefined;
    const obj = parsed as Record<string, unknown>;
    if (
      typeof obj.id !== 'string' ||
      typeof obj.rel_type !== 'string' ||
      !obj.target ||
      typeof obj.target !== 'object'
    ) {
      return undefined;
    }
    const targetObj = obj.target as Record<string, unknown>;
    if (typeof targetObj.Internal === 'string') {
      return {
        id: obj.id,
        rel_type: obj.rel_type,
        target: { Internal: targetObj.Internal },
      };
    }
    if (typeof targetObj.External === 'string') {
      return {
        id: obj.id,
        rel_type: obj.rel_type,
        target: { External: targetObj.External },
      };
    }
    return undefined;
  } catch {
    return undefined;
  }
}

export function readRelsEntries(relsEntry: LoroMap): SheetsCoreRelationship[] {
  const entries = asLoroMap(relsEntry.get('entries'));
  if (!entries) return [];
  const rels: SheetsCoreRelationship[] = [];
  for (const key of entries.keys().sort()) {
    const parsed = parseRelationshipJson(entries.get(key));
    if (parsed) rels.push(parsed);
  }
  return rels;
}

function serializeRelsXml(entries: SheetsCoreRelationship[]): string {
  const sorted = [...entries].sort((a, b) =>
    a.id < b.id ? -1 : a.id > b.id ? 1 : 0
  );
  const body = sorted
    .map((rel) => {
      if ('External' in rel.target) {
        return `<Relationship Id="${escapeXmlAttr(rel.id)}" Type="${escapeXmlAttr(rel.rel_type)}" Target="${escapeXmlAttr(rel.target.External)}" TargetMode="External"/>`;
      }
      return `<Relationship Id="${escapeXmlAttr(rel.id)}" Type="${escapeXmlAttr(rel.rel_type)}" Target="${escapeXmlAttr(rel.target.Internal)}"/>`;
    })
    .join('');
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="${RELS_PACKAGE_NS}">${body}</Relationships>`;
}

/** Text that the spreadsheet cell parser would otherwise read as a number, date, boolean, or formula. */
function needsLiteralPrefix(text: string): boolean {
  if (!/^\p{L}/u.test(text)) return true;
  if (/^\s*(?:true|false)\s*$/i.test(text)) return true;
  return /^(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?[\s\-/,]*\d/i.test(
    text
  );
}

export function isDateFormat(code: string): boolean {
  const tokens = code
    .replace(/"[^"]*"|\\.|\[(?![hms]+\])[^\]]*\]/gi, '')
    .split(';')[0];
  return /[dy]/i.test(tokens) || (/m/i.test(tokens) && !/[hs]/i.test(tokens));
}

export function isPercentFormat(code: string): boolean {
  const tokens = code.replace(/"[^"]*"|\\.|_.|\*.|\[[^\]]*\]/g, '');
  return tokens.includes('%');
}

/** Converts a `sheets_core` `StoredCell` into a UI `SpreadsheetCell`. */
export function storedCellToSpreadsheetCell(
  stored: SheetsCoreStoredCell,
  styles: XlsxStylesheet,
  date1904: boolean
): SpreadsheetCell | undefined {
  const styleIdx = stored.style_idx ?? 0;
  const style: SpreadsheetCellStyle =
    styleIdx > 0 ? { ...styles.cellStyle(styleIdx) } : {};

  let value = '';
  const cellVal = stored.value;
  if (cellVal === 'Empty') {
    return Object.keys(style).length ? { value: '', ...style } : undefined;
  }

  if ('Number' in cellVal) {
    let n = Object.is(cellVal.Number, -0) ? 0 : cellVal.Number;
    if (date1904 && isDateFormat(styles.numberFormat(styleIdx))) {
      n += 1462;
    }
    value = String(n);
    if (style.format === 'text') delete style.format;
  } else if ('Text' in cellVal) {
    const raw = cellVal.Text;
    value =
      raw === ''
        ? ''
        : style.format === 'text' || !needsLiteralPrefix(raw)
          ? raw
          : `'${raw}`;
  } else if ('Bool' in cellVal) {
    value = cellVal.Bool ? 'TRUE' : 'FALSE';
    if (style.format === 'text') delete style.format;
  } else if ('Error' in cellVal) {
    value = KNOWN_ERRORS.has(cellVal.Error)
      ? cellVal.Error
      : `'${cellVal.Error}`;
    if (style.format === 'text') delete style.format;
  } else if ('Formula' in cellVal) {
    const expr = cellVal.Formula.expression.startsWith('=')
      ? cellVal.Formula.expression.slice(1)
      : cellVal.Formula.expression;
    value = expr ? `=${expr}` : '';
    if (style.format === 'text') delete style.format;
  }

  if (!value && !Object.keys(style).length) return undefined;
  return { value, ...style };
}

/**
 * Coerces a UI cell input string into the exact `sheets_core` `CellValue` enum.
 * Matches `crates/office/sheets/core/src/types.rs` serde JSON representation.
 */
export function coerceUiValueToSheetsCoreValue(
  raw: string,
  options: { isTextFormatted?: boolean; isPercentFormatted?: boolean } = {}
): SheetsCoreCellValue {
  if (raw === '') return 'Empty';

  if (raw.startsWith('=')) {
    if (options.isTextFormatted) {
      return { Text: raw };
    }
    return {
      Formula: {
        expression: raw.slice(1),
        cached: null,
      },
    };
  }

  if (raw.startsWith("'")) {
    return { Text: raw.slice(1) };
  }

  if (options.isTextFormatted) {
    return { Text: raw };
  }

  const trimmed = raw.trim();
  if (!trimmed) return { Text: raw };

  const upper = trimmed.toUpperCase();
  if (upper === 'TRUE') return { Bool: true };
  if (upper === 'FALSE') return { Bool: false };
  if (KNOWN_ERRORS.has(upper)) return { Error: upper };

  if (options.isPercentFormatted) {
    const pct = PERCENT_INPUT.exec(trimmed);
    if (pct) {
      const n = Number(pct[1]) / 100;
      if (Number.isFinite(n)) {
        return { Number: Object.is(n, -0) ? 0 : n };
      }
    }
  }

  if (NUMERIC_INPUT.test(trimmed)) {
    const n = Number(trimmed);
    if (Number.isFinite(n)) {
      return { Number: Object.is(n, -0) ? 0 : n };
    }
  }

  return { Text: raw };
}

/**
 * Ordered list of live `SheetId`s present in both `sheetOrder` and `sheets`,
 * deduplicated deterministically (mirrors `sheets_core/src/schema.rs:284-303`).
 */
export function liveSheetsCoreIds(doc: LoroDoc): string[] {
  const order = doc.getMovableList(SHEET_ORDER_CONTAINER);
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const seen = new Set<string>();
  const result: string[] = [];

  for (let i = 0; i < order.length; i++) {
    const rawId = order.get(i);
    if (typeof rawId !== 'string' || !rawId) continue;
    if (!asLoroMap(sheetsMap.get(rawId))) continue;
    if (!seen.has(rawId)) {
      seen.add(rawId);
      result.push(rawId);
    }
  }

  return result;
}

/**
 * Deterministically disambiguates case-insensitive duplicate sheet names
 * across concurrent peers (mirrors `sheets_core/src/schema.rs:307-356`).
 */
export function resolveUniqueSheetsCoreNames(
  doc: LoroDoc,
  liveIds: readonly string[]
): string[] {
  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  const usedLower = new Set<string>();
  const resolved: string[] = [];

  for (const sheetId of liveIds) {
    const entry = asLoroMap(sheetsMap.get(sheetId));
    const baseName = (entry ? readString(entry, 'name') : undefined) || 'Sheet';
    const lower = baseName.toLowerCase();
    if (!usedLower.has(lower)) {
      usedLower.add(lower);
      resolved.push(baseName);
      continue;
    }

    let suffix = 2;
    for (;;) {
      const tag = ` (${suffix++})`;
      const maxPrefix = Math.max(0, MAX_SHEET_NAME_CHARS - [...tag].length);
      let prefix = [...baseName].slice(0, maxPrefix).join('');
      while (prefix.endsWith("'")) prefix = prefix.slice(0, -1);
      const candidate = prefix.trim() ? `${prefix}${tag}` : `Sheet${tag}`;
      if (!usedLower.has(candidate.toLowerCase())) {
        usedLower.add(candidate.toLowerCase());
        resolved.push(candidate);
        break;
      }
    }
  }

  return resolved;
}

/** Reads all offloaded asset descriptors from `opcAssets`. */
export function readSheetsCoreAssets(doc: LoroDoc): {
  byPartPath: Map<string, SheetsCoreAssetDescriptor>;
  byBlobRef: Map<string, SheetsCoreAssetDescriptor>;
} {
  const byPartPath = new Map<string, SheetsCoreAssetDescriptor>();
  const byBlobRef = new Map<string, SheetsCoreAssetDescriptor>();
  const assetsMap = doc.getMap(OPC_ASSETS_CONTAINER);

  for (const key of assetsMap.keys().sort()) {
    const desc = parseAssetDescriptorJson(assetsMap.get(key));
    if (!desc) continue;
    byPartPath.set(normalizeOpcPath(key), desc);
    byBlobRef.set(desc.blob_ref, desc);
  }

  return { byPartPath, byBlobRef };
}

/**
 * Builds an in-memory `XlsxArchive` view over a `sheets_core` `LoroDoc`,
 * synthesizing `.rels` XML from `opcRels[*].entries` so live relationship
 * mutations (sheets, drawings, images) are always visible to XML readers.
 */
export function buildSheetsCoreArchive(doc: LoroDoc): {
  archive: XlsxArchive;
  mainPart: string;
} {
  const entriesByLower = new Map<
    string,
    { name: string; read: () => Uint8Array }
  >();

  const register = (partPath: string, read: () => Uint8Array) => {
    const name = stripLeadingSlash(partPath);
    entriesByLower.set(name.toLowerCase(), { name, read });
  };

  const meta = doc.getMap(SHEETS_META_CONTAINER);
  const mainPart = readString(meta, 'main_part') ?? '/xl/workbook.xml';
  const wbRaw = readString(meta, 'workbook_raw');
  if (wbRaw !== undefined) {
    register(mainPart, () => textEncoder.encode(wbRaw));
  }

  const typesRaw = readString(doc.getMap(OPC_TYPES_CONTAINER), 'raw');
  if (typesRaw !== undefined) {
    register('/[Content_Types].xml', () => textEncoder.encode(typesRaw));
  }

  const partsMap = doc.getMap(OPC_PARTS_CONTAINER);
  for (const key of partsMap.keys().sort()) {
    const entry = asLoroMap(partsMap.get(key));
    const raw = entry ? readString(entry, 'raw') : undefined;
    if (raw !== undefined) {
      register(key, () => textEncoder.encode(raw));
    }
  }

  const sheetsMap = doc.getMap(SHEETS_CONTAINER);
  for (const sheetId of sheetsMap.keys().sort()) {
    const entry = asLoroMap(sheetsMap.get(sheetId));
    if (!entry) continue;
    const partPath = readString(entry, 'part_path');
    const rawXml = readString(entry, 'raw_xml');
    if (partPath && rawXml !== undefined) {
      register(partPath, () => textEncoder.encode(rawXml));
    }
  }

  const relsMap = doc.getMap(OPC_RELS_CONTAINER);
  for (const key of relsMap.keys().sort()) {
    const entry = asLoroMap(relsMap.get(key));
    if (!entry) continue;
    const rels = readRelsEntries(entry);
    register(key, () => textEncoder.encode(serializeRelsXml(rels)));
  }

  const names = [...entriesByLower.values()].map((entry) => entry.name);
  return {
    mainPart: stripLeadingSlash(mainPart),
    archive: {
      names,
      read(name: string) {
        const normalized = stripLeadingSlash(name).toLowerCase();
        return entriesByLower.get(normalized)?.read();
      },
    },
  };
}
