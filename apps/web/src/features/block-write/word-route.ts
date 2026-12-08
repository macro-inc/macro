import { createSearchParamsCodec } from '@app/lib/split-router';
import { z } from 'zod';

/** Route search that opens a Word document at a search hit. */
export const wordDetailSearch = {
  namespace: 'word-detail',
  schema: z.object({
    documentId: z.string(),
    /** The paragraph the hit's chunk starts at. */
    blockId: z.string(),
    /** Text to find from that paragraph on and select. */
    query: z.string(),
    seek: z.string(),
  }),
  defaults: { documentId: '', blockId: '', query: '', seek: '' },
};

export const wordDetailSearchCodec = createSearchParamsCodec(wordDetailSearch);

/** A search hit for the editor to open at: its paragraph and the text to
 * find from there. `seek` makes a repeated click a new hit. */
export type WordSearchHit = { blockId: string; query: string; seek: string };

/** The hit a route search names for this document, if any. */
export function wordSearchHit(
  search: { documentId: string; blockId: string; query: string; seek: string },
  documentId: string
): WordSearchHit | undefined {
  if (!search.blockId) return;
  if (search.documentId && search.documentId !== documentId) return;
  return { blockId: search.blockId, query: search.query, seek: search.seek };
}

/** Where a Word document's search hit points. */
export type DocxSearchNode =
  | { kind: 'page'; page: number }
  | { kind: 'block'; blockId: string };

const BLOCK_NODE = /^block:(.+)$/;
const PAGE_NODE = /^\d+$/;

/**
 * Decodes a Word document hit's `node_id`, the one place it is read. Search
 * indexes a Word document either from its converted PDF, one chunk per page
 * (`"3"`), or from its live copy, chunks starting at a paragraph
 * (`"block:12"`; search_processing_service `DocxNodeId`). Anything else is
 * undefined.
 */
export function decodeDocxSearchNode(
  nodeId: string | null | undefined
): DocxSearchNode | undefined {
  if (!nodeId) return;
  const block = BLOCK_NODE.exec(nodeId);
  if (block) return { kind: 'block', blockId: block[1] };
  if (PAGE_NODE.test(nodeId)) return { kind: 'page', page: Number(nodeId) };
}
