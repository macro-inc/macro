import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { storageServiceClient } from '@service-storage/client';
import type { PipelineRecord } from '@service-storage/generated/schemas/pipelineRecord';
import { AsyncBatcher } from '@tanstack/pacer';
import {
  type Query,
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { crmKeys } from './keys';
import { canonicalRecordId } from './previews';

/**
 * The most ids `POST /crm/pipelines/{id}/previews` takes; the server refuses
 * a request with more (`crm::domain::pipelines::records::MAX_RECORD_PREVIEWS`).
 */
export const MAX_PIPELINE_RECORD_PREVIEWS = 100;

/** Named records of one pipeline by canonical id; an id left out is not named. */
export type PipelineRecordPreviewFetch = (
  pipelineId: string,
  recordIds: string[]
) => Promise<Map<string, PipelineRecord>>;

type Request = {
  pipelineId: string;
  recordId: string;
  resolve: (record: PipelineRecord | null) => void;
  reject: (error: unknown) => void;
};

/** One request per pipeline among `requests`, each pipeline's failure its own. */
async function fetchByPipeline(
  fetch: PipelineRecordPreviewFetch,
  requests: Request[]
): Promise<Map<string, PromiseSettledResult<Map<string, PipelineRecord>>>> {
  const ids = new Map<string, Set<string>>();
  for (const request of requests) {
    const pipelineIds = ids.get(request.pipelineId) ?? new Set<string>();
    pipelineIds.add(request.recordId);
    ids.set(request.pipelineId, pipelineIds);
  }
  const pipelines = [...ids.keys()];
  const settled = await Promise.allSettled(
    pipelines.map((pipelineId) =>
      fetch(pipelineId, [...(ids.get(pipelineId) ?? [])])
    )
  );
  return new Map(
    pipelines.map((pipelineId, index) => [pipelineId, settled[index]])
  );
}

/**
 * Batches the names a pipeline's chips ask for into one request per pipeline;
 * TanStack Query owns caching and observer lifetimes. A batch holds at most
 * `MAX_PIPELINE_RECORD_PREVIEWS` records, so no pipeline's request exceeds it.
 */
export function createPipelineRecordPreviewBatcher(
  fetch: PipelineRecordPreviewFetch
) {
  const batcher = new AsyncBatcher<Request>(
    (requests) => fetchByPipeline(fetch, requests),
    {
      wait: 30,
      maxSize: MAX_PIPELINE_RECORD_PREVIEWS,
      onSuccess: (results, requests) => {
        for (const request of requests) {
          const result = results.get(request.pipelineId);
          if (!result || result.status === 'rejected') {
            request.reject(result?.reason);
            continue;
          }
          const id = canonicalRecordId(request.recordId);
          request.resolve((id && result.value.get(id)) ?? null);
        }
      },
      onError: (error, requests) => {
        for (const request of requests) request.reject(error);
      },
      throwOnError: false,
    }
  );
  return (pipelineId: string, recordId: string) =>
    new Promise<PipelineRecord | null>((resolve, reject) => {
      fireAndForget(
        batcher.addItem({ pipelineId, recordId, resolve, reject }),
        'crm'
      );
    });
}

/** Names through the pipeline's own access, by canonical id. */
export async function fetchPipelineRecordPreviews(
  previewRecords: typeof storageServiceClient.previewCrmPipelineRecords,
  pipelineId: string,
  recordIds: string[]
): Promise<Map<string, PipelineRecord>> {
  const preview = await throwOnErr(() =>
    previewRecords(pipelineId, { recordIds })
  );
  return new Map(preview.records.map((record) => [record.id, record]));
}

const loadPipelineRecordPreview = createPipelineRecordPreviewBatcher(
  (pipelineId, recordIds) =>
    fetchPipelineRecordPreviews(
      (id, body) => storageServiceClient.previewCrmPipelineRecords(id, body),
      pipelineId,
      recordIds
    )
);

function pipelineRecordPreviewOptions(
  pipelineId: string,
  recordId: string,
  enabled: boolean
) {
  return queryOptions({
    queryKey: crmKeys.pipelineRecordPreview(pipelineId, recordId).queryKey,
    queryFn: () => loadPipelineRecordPreview(pipelineId, recordId),
    enabled,
    staleTime: 60_000,
  });
}

/**
 * The name and detail a pipeline gives one record its rows reference, for a
 * viewer who can't open the record itself; `null` when the pipeline names it
 * neither.
 */
export function usePipelineRecordPreview(
  pipelineId: Accessor<string>,
  recordId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() =>
    pipelineRecordPreviewOptions(pipelineId(), recordId(), enabled())
  );
}

function normalizeRecordId(id: string): string {
  return canonicalRecordId(id) ?? id.trim().toLowerCase();
}

export function isPipelineRowsQueryKey(
  key: readonly unknown[],
  sortedRowsOnly = false
): boolean {
  if (key[0] !== 'crm') return false;
  if (key[1] === 'pipelineRows') return !sortedRowsOnly;
  if (
    key[1] !== 'pipeline' ||
    key[3] !== 'database-editor' ||
    key[5] !== 'rows'
  )
    return false;
  if (!sortedRowsOnly) return true;
  const query = key[6];
  if (
    typeof query === 'object' &&
    query !== null &&
    'sort' in query &&
    Array.isArray(query.sort)
  ) {
    return query.sort.length > 0;
  }
  return true;
}

/**
 * Cancels in-flight reads and invalidates pipeline row pages and only the
 * pipeline record previews of `recordIds`. Pure display-name edits skip
 * unsorted pipeline row pages (`sortedRowsOnly = true`) since their stored
 * cells and row order cannot change; visibility edits pass `sortedRowsOnly =
 * false` so projected `Last Interaction` cells refresh too.
 */
export async function invalidatePipelineRecordQueries(
  client: QueryClient,
  recordIds: Iterable<string>,
  isCurrent: () => boolean = () => true,
  sortedRowsOnly = true
): Promise<void> {
  const affected = new Set<string>();
  for (const raw of recordIds) {
    const normalized = normalizeRecordId(raw);
    if (normalized) affected.add(normalized);
  }
  const predicate = (query: Query): boolean => {
    const key = query.queryKey;
    if (isPipelineRowsQueryKey(key, sortedRowsOnly)) return true;
    if (
      key[0] === 'crm' &&
      key[1] === 'pipelineRecordPreview' &&
      typeof key[3] === 'string'
    ) {
      return affected.has(normalizeRecordId(key[3]));
    }
    return false;
  };
  await client.cancelQueries({ predicate });
  if (!isCurrent()) return;
  await client.invalidateQueries({ predicate });
}
