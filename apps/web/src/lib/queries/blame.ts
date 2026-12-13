import { syncServiceClient } from '@service-sync/client';
import { queryOptions, useQueries } from '@tanstack/solid-query';
import { createMemo } from 'solid-js';

async function fetchNodeBlame(documentId: string, nodeId: string) {
  const res = await syncServiceClient.getNodeBlame({ documentId, nodeId });
  if (!res.isOk()) throw new Error('blame_not_found');
  return res.value;
}

function nodeBlameQueryOptions(documentId: string, nodeId: string) {
  return queryOptions({
    queryKey: ['blame', documentId, nodeId],
    queryFn: () => fetchNodeBlame(documentId, nodeId),
    // Others keep editing: a hover a little later asks again.
    staleTime: 30_000,
    retry: false,
  });
}

export type NodeBlame = Awaited<ReturnType<typeof fetchNodeBlame>>;

/**
 * The latest edit among `nodeIds`, or undefined until every lookup has
 * settled (a refetch included), so an older edit never shows while a newer
 * one loads. Blame is recorded on the nodes an edit wrote: typing writes a
 * text node, not its paragraph, so a block's last edit is the latest over it
 * and its children. A node with no blame yet fails its lookup and is skipped.
 */
export function useLatestNodeBlame(
  documentId: string,
  nodeIds: () => readonly string[]
) {
  const queries = useQueries(() => ({
    queries: nodeIds().map((nodeId) =>
      nodeBlameQueryOptions(documentId, nodeId)
    ),
  }));
  return createMemo<NodeBlame | undefined>(() => {
    let latest: NodeBlame | undefined;
    for (const query of queries) {
      if (query.isPending || query.isFetching) return undefined;
      const data = query.data;
      if (data && (!latest || data.editedAt > latest.editedAt)) latest = data;
    }
    return latest;
  });
}
