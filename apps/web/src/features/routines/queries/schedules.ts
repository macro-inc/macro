import { removeAcceptedSuggestion } from '@app/features/routine-suggestions/queries/routine-suggestions';
import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { queryClient } from '@queries/client';
import { connectorKeys } from '@queries/connectors/keys';
import { type MutationCallbacks, withCallbacks } from '@queries/utils';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type { ActionConfiguration } from '@service-scheduled-action/generated/schemas/actionConfiguration';
import type { ActionConfigurationUpdate } from '@service-scheduled-action/generated/schemas/actionConfigurationUpdate';
import type { InProgressExecution } from '@service-scheduled-action/generated/schemas/inProgressExecution';
import { RoutineAppsCode } from '@service-scheduled-action/generated/schemas/routineAppsCode';
import type { ScheduledAction } from '@service-scheduled-action/generated/schemas/scheduledAction';
import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
} from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import { scheduledActionKeys } from './keys';
import { routineTargetKind } from './routine-draft';
import { routineAppsRefusal } from './run-refusal';
import { toRunChain } from './run-resource';

const QUERY_REFETCH_BEHAVIOR = {
  refetchOnMount: 'always' as const,
  refetchOnWindowFocus: 'always' as const,
};

function upsertSchedule(schedule: ScheduledAction) {
  if (schedule.id)
    queryClient.setQueryData(
      scheduledActionKeys.detail({ scheduleId: schedule.id }).queryKey,
      (current: ScheduledAction | undefined) =>
        current ? { ...current, ...schedule } : undefined
    );

  queryClient.setQueryData(
    scheduledActionKeys.list.queryKey,
    (current: ScheduledAction[] | undefined) => {
      if (!current) return [schedule];

      const index = current.findIndex((item) => item.id === schedule.id);
      if (index === -1) return [schedule, ...current];

      const next = [...current];
      next[index] = schedule;
      return next;
    }
  );
}

function removeSchedule(scheduleId: string) {
  queryClient.setQueryData(
    scheduledActionKeys.list.queryKey,
    (current: ScheduledAction[] | undefined) =>
      current?.filter((item) => item.id !== scheduleId) ?? current
  );
}

function patchScheduleEnabled(scheduleId: string, enabled: boolean) {
  queryClient.setQueryData(
    scheduledActionKeys.detail({ scheduleId }).queryKey,
    (current: ScheduledAction | undefined) =>
      current ? { ...current, enabled } : undefined
  );

  for (const key of [
    scheduledActionKeys.list.queryKey,
    scheduledActionKeys.subRoutines.queryKey,
  ])
    queryClient.setQueryData(key, (current: ScheduledAction[] | undefined) =>
      current?.map((item) =>
        item.id === scheduleId ? { ...item, enabled } : item
      )
    );
}

function fetchSchedules() {
  return throwOnErr(async () => await scheduledActionClient.listSchedules());
}

/** Passive navigation observers reuse cached data without refreshing on every drawer open. */
export function useSchedulesQuery(
  enabled: Accessor<boolean>,
  refreshOnMount = true
) {
  return useQuery(() => ({
    queryKey: scheduledActionKeys.list.queryKey,
    enabled: enabled(),
    queryFn: fetchSchedules,
    placeholderData: keepPreviousData,
    reconcile: 'id',
    ...QUERY_REFETCH_BEHAVIOR,
    refetchOnMount: refreshOnMount ? 'always' : false,
  }));
}

// Cached past unmount; closes over the resolved schedule id only.
function scheduleHistoryQueryOptions(
  scheduleId: string | null | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: scheduledActionKeys.history({
      scheduleId: scheduleId ?? '__none__',
    }).queryKey,
    enabled: enabled && Boolean(scheduleId),
    queryFn: async () =>
      throwOnErr(
        async () =>
          await scheduledActionClient.listHistory({ scheduleId: scheduleId! })
      ),
    ...QUERY_REFETCH_BEHAVIOR,
  });
}

export function useScheduleHistoryQuery(
  scheduleId: Accessor<string | null | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => scheduleHistoryQueryOptions(scheduleId(), enabled()));
}

// Cached past unmount; closes over the resolved ids only.
function runCascadeQueryOptions(
  scheduleId: string | undefined,
  runId: string | undefined
) {
  return queryOptions({
    queryKey: scheduledActionKeys.runCascade({
      scheduleId: scheduleId ?? '__none__',
      runId: runId ?? '__none__',
    }).queryKey,
    enabled: Boolean(scheduleId && runId),
    queryFn: async () =>
      toRunChain(
        await throwOnErr(
          async () =>
            await scheduledActionClient.getRunCascade({
              scheduleId: scheduleId!,
              runId: runId!,
            })
        )
      ),
    ...QUERY_REFETCH_BEHAVIOR,
  });
}

/**
 * The chain of routines a run (or a "Not started" record) belongs to. Runs
 * recorded before chains have none, and the server answers 404.
 */
export function useRunCascadeQuery(
  scheduleId: Accessor<string | undefined>,
  runId: Accessor<string | undefined>
) {
  return useQuery(() => runCascadeQueryOptions(scheduleId(), runId()));
}

// Cached past unmount; closes over the resolved schedule id only.
function codeUpgradesQueryOptions(
  scheduleId: string | null | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: scheduledActionKeys.codeUpgrades({
      scheduleId: scheduleId ?? '__none__',
    }).queryKey,
    enabled: enabled && Boolean(scheduleId),
    queryFn: async () =>
      throwOnErr(
        async () =>
          await scheduledActionClient.listCodeUpgrades({
            scheduleId: scheduleId!,
          })
      ),
    ...QUERY_REFETCH_BEHAVIOR,
  });
}

/** How the routine's code steps were brought to new SDKs, newest first. */
export function useCodeUpgradesQuery(
  scheduleId: Accessor<string | null | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => codeUpgradesQueryOptions(scheduleId(), enabled()));
}

// Cached past unmount; closes over the resolved schedule id only.
function unusableItemsQueryOptions(
  scheduleId: string | null | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: scheduledActionKeys.unusableItems({
      scheduleId: scheduleId ?? '__none__',
    }).queryKey,
    enabled: enabled && Boolean(scheduleId),
    queryFn: async () =>
      throwOnErr(
        async () =>
          await scheduledActionClient.listUnusableItems({
            scheduleId: scheduleId!,
          })
      ),
    ...QUERY_REFETCH_BEHAVIOR,
  });
}

/**
 * The routine's knobs whose picked item its owner can't use now: deleted,
 * trashed or out of their reach. Back from another tab, it checks again.
 */
export function useUnusableItemsQuery(
  scheduleId: Accessor<string | null | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => unusableItemsQueryOptions(scheduleId(), enabled()));
}

function fetchSubRoutines() {
  return throwOnErr(async () => await scheduledActionClient.listSubRoutines());
}

// Cached past unmount; closes over the resolved routine id only.
function childrenQueryOptions(scheduleId: string, enabled: boolean) {
  return queryOptions({
    queryKey: scheduledActionKeys.children({ scheduleId }).queryKey,
    enabled,
    queryFn: async () =>
      throwOnErr(
        async () => await scheduledActionClient.listChildren({ scheduleId })
      ),
    ...QUERY_REFETCH_BEHAVIOR,
  });
}

/** What one routine's runs created, finished one-time ones included. */
export function useChildrenQuery(
  scheduleId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => childrenQueryOptions(scheduleId(), enabled()));
}

/**
 * Read a routine's children now, as a delete would remove them: fresh, and
 * failing at once, offline too, rather than retrying while the confirmation
 * is open.
 */
export function fetchChildren(scheduleId: string) {
  return ResultAsync.fromPromise(
    queryClient.fetchQuery({
      ...childrenQueryOptions(scheduleId, true),
      staleTime: 0,
      retry: false,
      networkMode: 'always',
    }),
    (error) => error
  );
}

/** Every active routine another routine's run created. */
export function useSubRoutinesQuery(enabled: Accessor<boolean>) {
  return useQuery(() => ({
    queryKey: scheduledActionKeys.subRoutines.queryKey,
    enabled: enabled(),
    queryFn: fetchSubRoutines,
    placeholderData: keepPreviousData,
    reconcile: 'id',
    ...QUERY_REFETCH_BEHAVIOR,
  }));
}

export function invalidateSchedules() {
  return Promise.all([
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.list.queryKey,
    }),
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.subRoutines.queryKey,
    }),
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.children._def,
    }),
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.detail._def,
    }),
    // A save may have repicked one, or picked one its owner can't use.
    queryClient.invalidateQueries({
      queryKey: scheduledActionKeys.unusableItems._def,
    }),
  ]);
}

function _invalidateScheduleHistory(scheduleId: string) {
  return queryClient.invalidateQueries({
    queryKey: scheduledActionKeys.history({ scheduleId }).queryKey,
  });
}

/** A routine to create, and the suggestion it is saved from, if any. */
export type CreateScheduleRequest = {
  body: ActionConfiguration;
  suggestionId?: string;
};

export function useCreateScheduleMutation(
  callbacks?: MutationCallbacks<ScheduledAction, Error, CreateScheduleRequest>,
  /** Whether the user created the routine or duplicated one, for analytics. */
  source: 'new' | 'duplicate' = 'new'
) {
  return useMutation(() => ({
    mutationFn: async (request: CreateScheduleRequest) =>
      throwOnErr(
        async () =>
          await scheduledActionClient.createSchedule(request.body, {
            suggestionId: request.suggestionId,
          })
      ),
    ...withCallbacks(
      {
        onSuccess: async (schedule, request) => {
          // Client-side until scheduled_action reports to PostHog itself.
          analytics.track('routine_created', {
            routineId: schedule.id ?? undefined,
            source: request.suggestionId ? 'suggestion' : source,
            suggestionId: request.suggestionId,
            triggerType: schedule.trigger.type,
            targetKind: routineTargetKind(schedule),
          });
          upsertSchedule(schedule);
          if (request.suggestionId)
            await removeAcceptedSuggestion(request.suggestionId);
          await invalidateSchedules();
        },
      },
      callbacks
    ),
  }));
}

export function useUpdateScheduleMutation(
  callbacks?: MutationCallbacks<
    ScheduledAction,
    Error,
    { scheduleId: string; body: ActionConfigurationUpdate }
  >
) {
  return useMutation(() => ({
    mutationFn: async (args: {
      scheduleId: string;
      body: ActionConfigurationUpdate;
    }) =>
      throwOnErr(async () => await scheduledActionClient.updateSchedule(args)),
    ...withCallbacks(
      {
        onSuccess: async (schedule) => {
          upsertSchedule(schedule);
          await invalidateSchedules();
        },
      },
      callbacks
    ),
  }));
}

type ScheduleActivation = { scheduleId: string; enabled: boolean };
type ScheduleActivationContext = { previousEnabled: boolean | undefined };

/**
 * Patches and rolls back only the row's `enabled` flag, so a failed toggle
 * cannot undo an autosave or claim update that reached the same row meanwhile.
 */
export function useSetScheduleEnabledMutation(
  callbacks?: MutationCallbacks<
    ScheduledAction,
    Error,
    ScheduleActivation,
    ScheduleActivationContext
  >
) {
  return useMutation(() => ({
    mutationFn: async (args: ScheduleActivation) =>
      throwOnErr(async () => await scheduledActionClient.setEnabled(args)),
    ...withCallbacks<
      ScheduledAction,
      Error,
      ScheduleActivation,
      ScheduleActivationContext
    >(
      {
        onMutate: async ({ scheduleId, enabled }) => {
          await Promise.all([
            queryClient.cancelQueries({
              queryKey: scheduledActionKeys.list.queryKey,
            }),
            queryClient.cancelQueries({
              queryKey: scheduledActionKeys.detail({ scheduleId }).queryKey,
            }),
          ]);
          const previousEnabled =
            queryClient.getQueryData<ScheduledAction>(
              scheduledActionKeys.detail({ scheduleId }).queryKey
            )?.enabled ??
            queryClient
              .getQueryData<ScheduledAction[]>(
                scheduledActionKeys.list.queryKey
              )
              ?.find((item) => item.id === scheduleId)?.enabled;
          patchScheduleEnabled(scheduleId, enabled);
          return { previousEnabled };
        },
        onError: (_error, { scheduleId }, context) => {
          if (context?.previousEnabled !== undefined) {
            patchScheduleEnabled(scheduleId, context.previousEnabled);
          }
        },
        onSuccess: (schedule) => upsertSchedule(schedule),
        onSettled: () => invalidateSchedules(),
      },
      callbacks
    ),
  }));
}

/**
 * Keep a sub-routine as the owner's own routine. It joins the main list and
 * leaves its parent's, so both are read again.
 */
export function useDetachScheduleMutation(
  callbacks?: MutationCallbacks<ScheduledAction, Error, { scheduleId: string }>
) {
  return useMutation(() => ({
    mutationFn: async (args: { scheduleId: string }) =>
      throwOnErr(async () => await scheduledActionClient.detach(args)),
    ...withCallbacks(
      {
        onSuccess: async (schedule: ScheduledAction) => {
          if (schedule.id)
            queryClient.setQueryData(
              scheduledActionKeys.detail({ scheduleId: schedule.id }).queryKey,
              schedule
            );
          await invalidateSchedules();
        },
      },
      callbacks
    ),
  }));
}

function _useDeleteScheduleMutation(
  callbacks?: MutationCallbacks<
    { success: boolean },
    Error,
    { scheduleId: string }
  >
) {
  return useMutation(() => ({
    mutationFn: async ({ scheduleId }: { scheduleId: string }) =>
      throwOnErr(
        async () => await scheduledActionClient.deleteSchedule({ scheduleId })
      ),
    ...withCallbacks(
      {
        onSuccess: async (_result, variables) => {
          removeSchedule(variables.scheduleId);
          queryClient.removeQueries({
            queryKey: scheduledActionKeys.history({
              scheduleId: variables.scheduleId,
            }).queryKey,
          });
          await invalidateSchedules();
        },
      },
      callbacks
    ),
  }));
}

export function useRunScheduleNowMutation(
  callbacks?: MutationCallbacks<
    InProgressExecution,
    Error,
    { scheduleId: string }
  >
) {
  // History and claimed-state updates now arrive via the scheduled-action
  // websocket sync (features/routines/queries/sync.ts). Invalidating on
  // HTTP success would race the synthetic pending row from the `started`
  // event and wipe it before the server persists the real record — so the
  // success path is intentionally a no-op here. A run refused over its apps
  // sends no `started` or `stopped` event but leaves a failed row in history,
  // so that refusal refetches it. Other failures leave history to the sync:
  // a 409 means another run is going, and a refetch would drop its pending
  // row.
  return useMutation(() => ({
    mutationFn: async ({ scheduleId }: { scheduleId: string }) =>
      throwOnErr(
        async () => await scheduledActionClient.runNow({ scheduleId })
      ),
    ...withCallbacks(
      {
        // A run the server accepted, not its outcome; scheduled and event
        // runs never pass through the client.
        onSuccess: (_execution, { scheduleId }) => {
          const schedule =
            queryClient.getQueryData<ScheduledAction>(
              scheduledActionKeys.detail({ scheduleId }).queryKey
            ) ??
            queryClient
              .getQueryData<ScheduledAction[]>(
                scheduledActionKeys.list.queryKey
              )
              ?.find((item) => item.id === scheduleId);
          analytics.track('routine_run', {
            routineId: scheduleId,
            trigger: 'manual',
            targetKind: schedule && routineTargetKind(schedule),
          });
        },
        onError: (error, { scheduleId }) => {
          const refusal = routineAppsRefusal(error);
          if (!refusal) return;
          queryClient.invalidateQueries({
            queryKey: scheduledActionKeys.history({ scheduleId }).queryKey,
          });
          queryClient.invalidateQueries({
            queryKey: scheduledActionKeys.detail({ scheduleId }).queryKey,
          });
          // The refusal points at Connections, whose statuses come from the
          // connectors list: it may predate a disconnect on another device.
          if (refusal.reason === RoutineAppsCode.apps_not_connected) {
            queryClient.invalidateQueries({
              queryKey: connectorKeys.list.queryKey,
            });
          }
        },
      },
      callbacks
    ),
  }));
}

/**
 * Stop a routine's run in progress. The run ends on the server shortly
 * after; its end and the released claim arrive through the scheduled-action
 * websocket sync, like a run's start, so success refetches nothing.
 */
export function useStopRoutineRunMutation(
  callbacks?: MutationCallbacks<void, Error, { scheduleId: string }>
) {
  return useMutation(() => ({
    mutationFn: async ({ scheduleId }: { scheduleId: string }) =>
      throwOnErr(
        async () => await scheduledActionClient.stopRun({ scheduleId })
      ),
    ...withCallbacks(
      {
        // A run stopped before it was announced sends no end over the
        // websocket; reread the lists so its released claim shows. Not
        // awaited: the stop is done once the server took it.
        onSuccess: () => {
          fireAndForget(invalidateSchedules(), 'routines');
        },
      },
      callbacks
    ),
  }));
}
