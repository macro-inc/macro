import { createSearchParamsCodec, isRecord } from '@app/lib/split-router';
import { isBlockAlias, resolveBlockAlias } from '@core/constant/allBlocks';
import { z } from 'zod';
import { URL_PARAMS } from './constants';

export const markdownDetailSearch = {
  namespace: 'markdown-detail',
  schema: z.object({
    documentId: z.string(),
    nodeId: z.string(),
    commentId: z.string(),
    seek: z.string(),
  }),
  defaults: { documentId: '', nodeId: '', commentId: '', seek: '' },
};

export const markdownDetailSearchCodec =
  createSearchParamsCodec(markdownDetailSearch);

/**
 * Route search that opens a markdown document (a task too) at the Discussion
 * comment its split params name, or undefined for other content. A touch page
 * mounts the document as a full block that ignores its params and can remount
 * while it opens; the route keeps the request so every mount delivers it.
 */
export function markdownCommentRoute(content: {
  type: string;
  id: string;
  params?: unknown;
}) {
  const commentId = isRecord(content.params)
    ? content.params[URL_PARAMS.commentId]
    : undefined;
  const blockType = isBlockAlias(content.type)
    ? resolveBlockAlias(content.type)
    : content.type;
  if (blockType !== 'md' || typeof commentId !== 'string' || !commentId)
    return;
  return {
    [markdownDetailSearch.namespace]: markdownDetailSearchCodec.serialize({
      documentId: content.id,
      nodeId: '',
      commentId,
      seek: crypto.randomUUID(),
    })!,
  };
}
