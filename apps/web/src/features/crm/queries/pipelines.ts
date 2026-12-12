import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import { storageServiceClient } from '@service-storage/client';
import {
  type QueryClient,
  type QueryKey,
  queryOptions,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type {
  PipelineRestore,
  PipelinesSource,
  PipelineTrashSource,
} from '../context/pipelines';
import type { Pipeline } from '../core/pipeline';
import type { CrmQueryDependencies } from './dependencies';
import { crmKeys } from './keys';

type PipelineListDependencies = {
  storage: Pick<CrmQueryDependencies['storage'], 'listCrmPipelines'>;
};

type PipelineTrashDependencies = Pick<CrmQueryDependencies, 'client'> & {
  storage: Pick<
    CrmQueryDependencies['storage'],
    'listTrashedCrmPipelines' | 'trashCrmPipeline'
  >;
};

type PipelinesSourceDependencies = Pick<
  CrmQueryDependencies,
  'client' | 'feedback'
> & {
  storage: Pick<
    CrmQueryDependencies['storage'],
    | 'listCrmPipelines'
    | 'createCrmPipeline'
    | 'renameCrmPipeline'
    | 'trashCrmPipeline'
  >;
};

/**
 * The team's pipelines, read again whenever a reader mounts or the app comes
 * back into view or online: nothing tells this client a pipeline was created,
 * renamed or trashed elsewhere (an agent's code run, another device), or
 * shared with or unshared from the viewer. A change of CRM access refetches
 * every active query as well.
 */
function pipelinesQueryOptions(
  deps: PipelineListDependencies,
  teamId: string | undefined
) {
  return queryOptions({
    queryKey: crmKeys.pipelines(teamId).queryKey,
    queryFn: () => throwOnErr(() => deps.storage.listCrmPipelines()),
    enabled: !!teamId,
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

/**
 * The viewer's own trashed pipelines, read again whenever the Trash mounts or
 * the app comes back into view, as the live list is: a pipeline trashed
 * elsewhere (another device, an agent) tells this client nothing.
 */
function trashedPipelinesQueryOptions(
  deps: Pick<PipelineTrashDependencies, 'storage'>,
  teamId: string | undefined
) {
  return queryOptions({
    queryKey: crmKeys.pipelines(teamId)._ctx.trashed.queryKey,
    queryFn: () => throwOnErr(() => deps.storage.listTrashedCrmPipelines()),
    enabled: !!teamId,
    staleTime: 0,
    refetchOnWindowFocus: true,
    reconcile: 'id',
  });
}

/** Whether the viewer holds a grant on any of the team's pipelines; read only while a team is given. */
export function useHasPipelines(
  teamId: Accessor<string | undefined>
): Accessor<boolean> {
  return createHasPipelines(
    { storage: storageServiceClient, client: useQueryClient() },
    teamId
  );
}

export function createHasPipelines(
  deps: PipelineListDependencies & Pick<CrmQueryDependencies, 'client'>,
  teamId: Accessor<string | undefined>
): Accessor<boolean> {
  const list = createPipelineList(deps, teamId);
  return () => (list.pipelines()?.length ?? 0) > 0;
}

/** The pipelines the viewer can open; read only while a team is given. */
export function createPipelineList(
  deps: PipelineListDependencies & Pick<CrmQueryDependencies, 'client'>,
  teamId: Accessor<string | undefined>
): {
  /** Undefined until the list is first read. */
  pipelines: Accessor<Pipeline[] | undefined>;
  /** The first read is in flight. */
  loading: Accessor<boolean>;
} {
  const query = useQuery(
    () => pipelinesQueryOptions(deps, teamId()),
    () => deps.client
  );
  return {
    pipelines: () => (queryReadyGate(query) ? query.data : undefined),
    loading: () => query.isLoading,
  };
}

/**
 * Writes a local change to a cached pipeline list. It keeps the read time of
 * the list it changes, so `readAt` moves only when the server is read; a list
 * the server has not returned yet keeps none.
 */
export function patchPipelineList(
  client: QueryClient,
  queryKey: QueryKey,
  change: (before: Pipeline[] | undefined) => Pipeline[] | undefined
) {
  client.setQueryData<Pipeline[]>(queryKey, change, {
    updatedAt: client.getQueryState(queryKey)?.dataUpdatedAt ?? 0,
  });
}

// The trash route answers a viewer who isn't the pipeline's owner (any
// more) with 401, as it answers one whose pipeline is gone with 404.
const GONE_CODES: ReadonlySet<string> = new Set([
  'NOT_FOUND',
  'FORBIDDEN',
  'UNAUTHORIZED',
]);

/**
 * Takes a pipeline out of the Trash. Only its owner can, so the server
 * refuses anyone else as it refuses a pipeline that is gone.
 */
function restorePipeline(
  deps: PipelineTrashDependencies,
  pipeline: Pipeline
): Promise<PipelineRestore> {
  return Telemetry.span('crm.pipeline.restore', async (span) => {
    span.setAttr('crm.pipeline.id', pipeline.id);
    const canCache = captureQueryAuthorization();
    const result = await deps.storage.trashCrmPipeline(pipeline.id, false);
    if (result.isErr()) {
      const outcome: PipelineRestore = result.error.some(({ code }) =>
        GONE_CODES.has(code)
      )
        ? 'gone'
        : 'failed';
      span.setAttr('crm.pipeline.restore.refusal', outcome);
      if (outcome === 'gone')
        fireAndForget(
          deps.client.invalidateQueries({
            queryKey: crmKeys.pipelines(pipeline.teamId)._ctx.trashed.queryKey,
          }),
          'crm'
        );
      return outcome;
    }

    // The sidebar shows it at once, where the server lists it (by id), and
    // the Trash drops it; both are read again for what else changed.
    if (canCache()) {
      patchPipelineList(
        deps.client,
        crmKeys.pipelines(pipeline.teamId)._ctx.trashed.queryKey,
        (before) => before?.filter(({ id }) => id !== pipeline.id)
      );
      patchPipelineList(
        deps.client,
        crmKeys.pipelines(pipeline.teamId).queryKey,
        (before) => {
          if (!before || before.some(({ id }) => id === pipeline.id))
            return before;
          const restored = { ...pipeline, trashedAt: null };
          const at = before.findIndex(({ id }) => id > pipeline.id);
          return at === -1
            ? [...before, restored]
            : before.toSpliced(at, 0, restored);
        }
      );
    }
    fireAndForget(
      deps.client.invalidateQueries({
        queryKey: crmKeys.pipelines(pipeline.teamId).queryKey,
      }),
      'crm'
    );
    return 'restored';
  });
}

export function createPipelineTrashSource(
  deps: PipelineTrashDependencies,
  teamId: Accessor<string | undefined>
): PipelineTrashSource {
  return {
    query: useQuery(
      () => trashedPipelinesQueryOptions(deps, teamId()),
      () => deps.client
    ),
    restore: (pipeline) => restorePipeline(deps, pipeline),
  };
}

export function createPipelinesSource(
  deps: PipelinesSourceDependencies,
  teamId: Accessor<string | undefined>
): PipelinesSource {
  const query = useQuery(
    () => pipelinesQueryOptions(deps, teamId()),
    () => deps.client
  );
  const refresh = async () => {
    await deps.client.invalidateQueries({
      queryKey: crmKeys.pipelines(teamId()).queryKey,
    });
  };
  async function refreshAfterSave() {
    try {
      await refresh();
    } catch {
      deps.feedback.failure(
        'Saved, but could not refresh pipelines. Please refresh the view.'
      );
    }
  }
  function update(id: string, change?: Partial<Pipeline>) {
    patchPipelineList(
      deps.client,
      crmKeys.pipelines(teamId()).queryKey,
      (before) =>
        before?.flatMap((pipeline) =>
          pipeline.id === id
            ? change
              ? [{ ...pipeline, ...change }]
              : []
            : [pipeline]
        )
    );
  }
  return {
    pipelines: () => (queryReadyGate(query) ? query.data : []),
    loading: () => query.isLoading,
    error: () => query.isError,
    readAt: () =>
      queryReadyGate(query) && query.dataUpdatedAt > 0
        ? query.dataUpdatedAt
        : undefined,
    refresh,
    create: async (input) => {
      const canCache = captureQueryAuthorization();
      const pipeline = await throwOnErr(() =>
        deps.storage.createCrmPipeline(input)
      );
      if (canCache()) {
        patchPipelineList(
          deps.client,
          crmKeys.pipelines(pipeline.teamId).queryKey,
          (old) => [...(old ?? []), pipeline]
        );
      }
      fireAndForget(refreshAfterSave(), 'crm');
      return pipeline;
    },
    rename: async (id, name) => {
      const canCache = captureQueryAuthorization();
      await throwOnErr(() => deps.storage.renameCrmPipeline(id, name));
      if (canCache()) update(id, { name });
      fireAndForget(refreshAfterSave(), 'crm');
    },
    trash: async (id) => {
      const canCache = captureQueryAuthorization();
      await throwOnErr(() => deps.storage.trashCrmPipeline(id, true));
      if (canCache()) update(id);
      fireAndForget(refreshAfterSave(), 'crm');
    },
  };
}
