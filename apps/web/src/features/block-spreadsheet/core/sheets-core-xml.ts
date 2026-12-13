import type {
  DrawingPlacement,
  DrawingPoint,
} from '@macro-inc/spreadsheet/sheet-drawings';
import {
  DRAWING_NS,
  escapeXmlAttr,
  REL_NS,
  REL_NS_STRICT,
  XDR_NS,
} from './sheets-core-schema';
import {
  DEFAULT_COLUMN_WIDTH,
  type SpreadsheetLayout,
} from './spreadsheet-document';
import { EMU_PER_PIXEL } from './xlsx-drawings';

const DEFAULT_ROW_HEIGHT_PT = 15;

/**
 * Direct child elements of `<worksheet>` that must appear AFTER `<drawing>`
 * per ECMA-376 Part 1 §18.3.1.99 (`CT_Worksheet` element sequence).
 */
const WORKSHEET_POST_DRAWING_ELEMENTS = new Set([
  'legacyDrawing',
  'legacyDrawingHF',
  'drawingHF',
  'picture',
  'oleObjects',
  'controls',
  'webPublishItems',
  'tableParts',
  'extLst',
]);

const XML_TOKEN_RE =
  /<!--[\s\S]*?-->|<!\[CDATA\[[\s\S]*?\]\]>|<\?[\s\S]*?\?>|<!DOCTYPE[^>]*>|<\/(?:([A-Za-z_][\w.-]*):)?([A-Za-z_][\w.-]*)\s*>|<((?:[A-Za-z_][\w.-]*):)?([A-Za-z_][\w.-]*)((?:"[^"]*"|'[^']*'|[^>"'])*?)(\/?)>/g;

type WorksheetRootTag = {
  index: number;
  end: number;
  wsPrefix: string;
  attrs: string;
  selfClosing: boolean;
};

function findWorksheetRootTag(
  worksheetXml: string
): WorksheetRootTag | undefined {
  const tokenRe = new RegExp(XML_TOKEN_RE.source, 'g');
  for (
    let match = tokenRe.exec(worksheetXml);
    match !== null;
    match = tokenRe.exec(worksheetXml)
  ) {
    if (match[4] === 'worksheet') {
      return {
        index: match.index,
        end: match.index + match[0].length,
        wsPrefix: match[3] ?? '',
        attrs: match[5] ?? '',
        selfClosing: match[6] === '/',
      };
    }
  }
  return undefined;
}

function resolveWorksheetRelPrefix(
  attrs: string,
  relUri: string
): { rPrefix: string; updatedAttrs: string } {
  const declaredPrefixes = new Map<string, string>();
  const xmlnsRe = /\bxmlns:([A-Za-z_][\w.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
  for (const attrMatch of attrs.matchAll(xmlnsRe)) {
    declaredPrefixes.set(attrMatch[1], attrMatch[2] ?? attrMatch[3] ?? '');
  }

  for (const [prefix, uri] of declaredPrefixes) {
    if (uri === REL_NS || uri === REL_NS_STRICT) {
      return { rPrefix: prefix, updatedAttrs: attrs };
    }
  }

  let rPrefix = 'r';
  if (declaredPrefixes.has(rPrefix)) {
    let suffix = 1;
    while (declaredPrefixes.has(`r_rel${suffix}`)) suffix++;
    rPrefix = `r_rel${suffix}`;
  }
  return { rPrefix, updatedAttrs: `${attrs} xmlns:${rPrefix}="${relUri}"` };
}

function findDrawingInsertOffset(
  xml: string,
  startIndex: number
): number | undefined {
  let depth = 1;
  const bodyRe = new RegExp(XML_TOKEN_RE.source, 'g');
  bodyRe.lastIndex = startIndex;

  for (let match = bodyRe.exec(xml); match !== null; match = bodyRe.exec(xml)) {
    const localClose = match[2];
    const localOpen = match[4];
    if (localClose) {
      if (depth === 1 && localClose === 'worksheet') return match.index;
      if (depth > 1) depth--;
      continue;
    }
    if (localOpen) {
      if (depth === 1 && WORKSHEET_POST_DRAWING_ELEMENTS.has(localOpen)) {
        return match.index;
      }
      if (match[6] !== '/') depth++;
    }
  }
  return undefined;
}

/**
 * Splices `<[wsPrefix]drawing [rPrefix]:id="..."/>` as a direct child of the
 * root `<worksheet>` element in ECMA-376 sequence order:
 * - Inspects namespace bindings ONLY on the root `<worksheet>` element
 * - Preserves any namespace prefix on `<worksheet>` (e.g. `<x:worksheet>`)
 * - Expands self-closing `<worksheet .../>` cleanly
 * - Tracks element depth so nested `<extLst>` (e.g. inside `<sheetView>`) is
 *   never mistaken for a top-level `<worksheet>` child.
 */
export function spliceDrawingElementIntoWorksheet(
  worksheetXml: string,
  drawingRelId: string,
  strictOoxml: boolean
): string {
  const rootMatch = findWorksheetRootTag(worksheetXml);
  if (!rootMatch) {
    return `${worksheetXml}<drawing r:id="${escapeXmlAttr(drawingRelId)}"/>`;
  }

  const relUri = strictOoxml ? REL_NS_STRICT : REL_NS;
  const { rPrefix, updatedAttrs } = resolveWorksheetRelPrefix(
    rootMatch.attrs,
    relUri
  );
  const drawingTag = `<${rootMatch.wsPrefix}drawing ${rPrefix}:id="${escapeXmlAttr(drawingRelId)}"/>`;

  if (rootMatch.selfClosing) {
    return `${worksheetXml.slice(0, rootMatch.index)}<${rootMatch.wsPrefix}worksheet${updatedAttrs}>${drawingTag}</${rootMatch.wsPrefix}worksheet>${worksheetXml.slice(rootMatch.end)}`;
  }

  const updatedRootOpen = `<${rootMatch.wsPrefix}worksheet${updatedAttrs}>`;
  const rootDelta = updatedRootOpen.length - (rootMatch.end - rootMatch.index);
  const xmlWithRoot = `${worksheetXml.slice(0, rootMatch.index)}${updatedRootOpen}${worksheetXml.slice(rootMatch.end)}`;
  const insertOffset = findDrawingInsertOffset(
    xmlWithRoot,
    rootMatch.end + rootDelta
  );

  if (insertOffset !== undefined) {
    return `${xmlWithRoot.slice(0, insertOffset)}${drawingTag}${xmlWithRoot.slice(insertOffset)}`;
  }
  return `${xmlWithRoot}${drawingTag}`;
}

/**
 * Builds a self-contained `<xdr:oneCellAnchor>` picture element that declares
 * its own `xmlns:xdr`, `xmlns:a`, and `xmlns:r` bindings so it remains valid
 * XML even when appended into default-namespace or custom-prefixed `<wsDr>` parts.
 */
export function buildOneCellPictureAnchorXml(options: {
  shapeId: number;
  name: string;
  description?: string;
  relId: string;
  from: DrawingPoint;
  width: number;
  height: number;
  strictOoxml: boolean;
}): string {
  const cx = Math.max(1, Math.round(options.width * EMU_PER_PIXEL));
  const cy = Math.max(1, Math.round(options.height * EMU_PER_PIXEL));
  const colOff = Math.max(0, Math.round(options.from.x * EMU_PER_PIXEL));
  const rowOff = Math.max(0, Math.round(options.from.y * EMU_PER_PIXEL));
  const relUri = options.strictOoxml ? REL_NS_STRICT : REL_NS;
  const descrAttr = options.description
    ? ` descr="${escapeXmlAttr(options.description.slice(0, 1_000))}"`
    : '';
  return `<xdr:oneCellAnchor xmlns:xdr="${XDR_NS}" xmlns:a="${DRAWING_NS}" xmlns:r="${relUri}"><xdr:from><xdr:col>${options.from.column}</xdr:col><xdr:colOff>${colOff}</xdr:colOff><xdr:row>${options.from.row}</xdr:row><xdr:rowOff>${rowOff}</xdr:rowOff></xdr:from><xdr:ext cx="${cx}" cy="${cy}"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="${options.shapeId}" name="${escapeXmlAttr(options.name)}"${descrAttr}/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="${escapeXmlAttr(options.relId)}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="${cx}" cy="${cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>`;
}

export function appendAnchorToDrawingXml(
  drawingXml: string,
  anchorXml: string,
  strictOoxml: boolean
): string {
  // Handle self-closing empty `<xdr:wsDr .../>` as well as `<xdr:wsDr ...>...</xdr:wsDr>`.
  const selfClosing = /<((?:[A-Za-z_][\w.-]*:)?wsDr)\b([^>]*)\/>\s*$/.exec(
    drawingXml
  );
  if (selfClosing) {
    const [, tagName, attrs] = selfClosing;
    return `${drawingXml.slice(0, selfClosing.index)}<${tagName}${attrs}>${anchorXml}</${tagName}>`;
  }
  const closing = /<\/(?:[A-Za-z_][\w.-]*:)?wsDr>\s*$/.exec(drawingXml);
  if (closing) {
    return `${drawingXml.slice(0, closing.index)}${anchorXml}${drawingXml.slice(closing.index)}`;
  }
  const relUri = strictOoxml ? REL_NS_STRICT : REL_NS;
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="${XDR_NS}" xmlns:a="${DRAWING_NS}" xmlns:r="${relUri}">${anchorXml}</xdr:wsDr>`;
}

function pointToAbsolutePixels(
  point: DrawingPoint,
  layout?: SpreadsheetLayout,
  rowHeights?: Record<number, number>,
  defaultRowHeightPt = DEFAULT_ROW_HEIGHT_PT
): { x: number; y: number } {
  let x = point.x;
  const colWidths = layout?.columnWidths;
  for (let col = 0; col < point.column; col++) {
    x += colWidths?.[col] ?? DEFAULT_COLUMN_WIDTH;
  }
  let y = point.y;
  for (let row = 0; row < point.row; row++) {
    y += (rowHeights?.[row] ?? defaultRowHeightPt) / 0.75;
  }
  return { x: Math.max(0, x), y: Math.max(0, y) };
}

/**
 * Rewrites anchor placement XML on move/resize:
 * - Updates `<from>` and `<to>` markers for cell-anchored drawings
 * - Updates `<pos x="..." y="..."/>` for `<absoluteAnchor>` drawings
 * - Updates BOTH `<xdr:ext cx="..." cy="..."/>` and `<a:xfrm><a:ext cx="..." cy="..."/>`
 *   on resize without touching unrelated `<a:ext uri="..."/>` extension elements.
 */
export function rewriteAnchorPlacement(
  anchorXml: string,
  placement: DrawingPlacement,
  geometry?: {
    layout?: SpreadsheetLayout;
    rowHeights?: Record<number, number>;
    defaultRowHeightPt?: number;
  }
): string {
  const headerMatch =
    /^<((?:[A-Za-z_][\w.-]*:)?)(twoCellAnchor|oneCellAnchor|absoluteAnchor)\b/.exec(
      anchorXml
    );
  const p = headerMatch?.[1] ?? 'xdr:';
  const anchorKind = headerMatch?.[2];

  let rewritten = anchorXml;

  if (anchorKind === 'absoluteAnchor') {
    const abs = pointToAbsolutePixels(
      placement.from,
      geometry?.layout,
      geometry?.rowHeights,
      geometry?.defaultRowHeightPt
    );
    const xEmu = Math.max(0, Math.round(abs.x * EMU_PER_PIXEL));
    const yEmu = Math.max(0, Math.round(abs.y * EMU_PER_PIXEL));
    rewritten = rewritten.replace(
      /<((?:[A-Za-z_][\w.-]*:)?pos)\b[^>]*\/>/,
      `<$1 x="${xEmu}" y="${yEmu}"/>`
    );
  } else {
    const markerXml = (tag: 'from' | 'to', pt: DrawingPoint) =>
      `<${p}${tag}><${p}col>${pt.column}</${p}col><${p}colOff>${Math.max(0, Math.round(pt.x * EMU_PER_PIXEL))}</${p}colOff><${p}row>${pt.row}</${p}row><${p}rowOff>${Math.max(0, Math.round(pt.y * EMU_PER_PIXEL))}</${p}rowOff></${p}${tag}>`;

    rewritten = rewritten.replace(
      /<(?:[A-Za-z_][\w.-]*:)?from>[\s\S]*?<\/(?:[A-Za-z_][\w.-]*:)?from>/,
      markerXml('from', placement.from)
    );
    if (placement.to) {
      rewritten = rewritten.replace(
        /<(?:[A-Za-z_][\w.-]*:)?to>[\s\S]*?<\/(?:[A-Za-z_][\w.-]*:)?to>/,
        markerXml('to', placement.to)
      );
    }
  }

  if (
    !placement.to &&
    placement.width !== undefined &&
    placement.height !== undefined
  ) {
    const cx = Math.max(1, Math.round(placement.width * EMU_PER_PIXEL));
    const cy = Math.max(1, Math.round(placement.height * EMU_PER_PIXEL));
    // Update both anchor `<xdr:ext cx cy/>` and shape `<a:xfrm><a:ext cx cy/>`
    // while leaving `<a:ext uri="..."/>` extension nodes untouched.
    rewritten = rewritten.replace(
      /<((?:[A-Za-z_][\w.-]*:)?ext)\b(?=[^>]*\bcx=)(?=[^>]*\bcy=)[^>]*\/>/g,
      `<$1 cx="${cx}" cy="${cy}"/>`
    );
  }

  return rewritten;
}
