import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { dssFetch } from './client';
import type { DocumentBlockReactionInput } from './generated/schemas/documentBlockReactionInput';
import type { DocumentBlockReactions } from './generated/schemas/documentBlockReactions';

function reactionsPath(documentId: string) {
  return `/messages/document/${encodeURIComponent(documentId)}/block-reactions`;
}

function traceRequest<T>(
  operation: 'list' | 'react' | 'clear',
  documentId: string,
  blockId: string | undefined,
  request: () => Promise<T>
) {
  return Telemetry.span(`block_reactions.${operation}`, (span) => {
    span.setAttr('document_id', documentId);
    if (blockId) span.setAttr('block_id', blockId);
    return request();
  });
}

export const documentBlockReactionsClient = {
  list(documentId: string, signal?: AbortSignal) {
    return traceRequest('list', documentId, undefined, () =>
      throwOnErr(() =>
        dssFetch<DocumentBlockReactions[]>(reactionsPath(documentId), {
          signal,
        })
      )
    );
  },
  react(
    documentId: string,
    blockId: string,
    input: DocumentBlockReactionInput
  ) {
    return traceRequest('react', documentId, blockId, () =>
      throwOnErr(() =>
        dssFetch(
          `${reactionsPath(documentId)}/${encodeURIComponent(blockId)}`,
          {
            method: 'POST',
            body: JSON.stringify(input),
          }
        )
      )
    );
  },
  clear(documentId: string, blockId: string) {
    return traceRequest('clear', documentId, blockId, () =>
      throwOnErr(() =>
        dssFetch(
          `${reactionsPath(documentId)}/${encodeURIComponent(blockId)}`,
          {
            method: 'DELETE',
          }
        )
      )
    );
  },
};
