import {
  enableRoutineSharing,
  isFeatureEnabled,
} from '@core/constant/featureFlags';
import { throwOnErr } from '@core/util/result';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { scheduledActionClient } from '@service-scheduled-action/client';
import type {
  ActionConfigurationUpdate,
  RoutineTemplateUpdate,
  ScheduledAction,
} from '@service-scheduled-action/generated/schemas';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type { RoutineCreatorSource } from '../context/routine-sources';
import { scheduledActionKeys } from './keys';
import { draftToTemplateUpdateBody } from './routine-draft';
import { invalidateSchedules, upsertSchedule } from './schedules';

/**
 * The update the routine's owner is offered, or null: none newer than what
 * they accepted or ignored, a template no longer shared, or sharing off
 * (which the server answers with 404).
 */
async function fetchTemplateUpdate(
  scheduleId: string
): Promise<RoutineTemplateUpdate | null> {
  const result = await scheduledActionClient.getTemplateUpdate(scheduleId);
  if (
    result.isErr() &&
    result.error.some((error) => error.code === 'NOT_FOUND')
  )
    return null;
  const response = await throwOnErr(async () => result);
  return response.update ?? null;
}

function templateUpdateKey(scheduleId: string) {
  return scheduledActionKeys.templateUpdate({ scheduleId }).queryKey;
}

// Cached past unmount; closes over the resolved schedule id only.
function templateUpdateQueryOptions(scheduleId: string, enabled: boolean) {
  return queryOptions({
    queryKey: templateUpdateKey(scheduleId),
    enabled,
    queryFn: () => fetchTemplateUpdate(scheduleId),
  });
}

/** The template update offered for a routine, read only for its owner. */
export function useTemplateUpdateQuery(
  scheduleId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => templateUpdateQueryOptions(scheduleId(), enabled()));
}

type IgnoreVariables = {
  scheduleId: string;
  templateId: string;
  version: number;
};

/**
 * Stops offering a template update. It disappears at once and comes back
 * if the server refuses.
 */
export function useIgnoreTemplateUpdateMutation(callbacks: {
  onError(): void;
}) {
  return useMutation(() => ({
    mutationFn: (args: IgnoreVariables) =>
      Telemetry.span('routine.template.update.ignore', async (span) => {
        span.setAttr('routine.id', args.scheduleId);
        span.setAttr('routine.template_id', args.templateId);
        span.setAttr('routine.template.version', args.version);
        try {
          await throwOnErr(() =>
            scheduledActionClient.ignoreTemplateUpdate({
              scheduleId: args.scheduleId,
              body: { version: args.version },
            })
          );
        } catch (cause) {
          span.error('Ignoring the template update failed');
          throw cause;
        }
      }),
    onMutate: async (args: IgnoreVariables) => {
      const key = templateUpdateKey(args.scheduleId);
      await queryClient.cancelQueries({ queryKey: key });
      const previous = queryClient.getQueryData<RoutineTemplateUpdate | null>(
        key
      );
      queryClient.setQueryData(key, null);
      return { previous };
    },
    onError: (_error, args, context) => {
      if (context)
        queryClient.setQueryData(
          templateUpdateKey(args.scheduleId),
          context.previous
        );
      callbacks.onError();
    },
  }));
}

type AcceptVariables = {
  scheduleId: string;
  version: number;
  body: ActionConfigurationUpdate;
  parentSpan: TraceContext;
};

/**
 * Saving a template update's review: accepts that version for `routine`
 * with the reviewed draft as the routine's new setup. It updates the
 * routine; it never creates one.
 */
export function createTemplateUpdateSource(
  routine: ScheduledAction,
  update: { templateId: string; version: number }
): RoutineCreatorSource {
  const accept = useMutation(() => ({
    mutationFn: (args: AcceptVariables) =>
      args.parentSpan.run(() =>
        throwOnErr(() =>
          scheduledActionClient.acceptTemplateUpdate({
            scheduleId: args.scheduleId,
            body: { version: args.version, routine: args.body },
          })
        )
      ),
    onSuccess: async (saved: ScheduledAction, args: AcceptVariables) => {
      upsertSchedule(saved);
      // Hidden at once, then read again: a newer version may have been
      // published while this one was reviewed.
      const key = templateUpdateKey(args.scheduleId);
      queryClient.setQueryData(key, null);
      await Promise.all([
        queryClient.invalidateQueries({ queryKey: key }),
        invalidateSchedules(),
      ]);
    },
  }));
  return {
    pending: () => accept.isPending,
    create(draft) {
      const scheduleId = routine.id;
      // Templates follow the sharing flag at every entry point.
      if (!scheduleId || !isFeatureEnabled(enableRoutineSharing))
        return Promise.reject(new Error('Routine sharing is unavailable.'));
      return Telemetry.span('routine.template.update.accept', async (span) => {
        span.setAttr('routine.id', scheduleId);
        span.setAttr('routine.template_id', update.templateId);
        span.setAttr('routine.template.version', update.version);
        try {
          await accept.mutateAsync({
            scheduleId,
            version: update.version,
            body: draftToTemplateUpdateBody(draft, routine),
            parentSpan: span,
          });
          return scheduleId;
        } catch (cause) {
          span.error('Accepting the template update failed');
          throw cause;
        }
      });
    },
  };
}
