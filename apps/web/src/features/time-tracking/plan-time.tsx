import { t } from '@app/lib/i18n';
import { useUserId } from '@core/context/user';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { type DialogHandle, type ManagedDialogProps, openDialog } from '@ui';
import type { JSX } from 'solid-js';
import { planReasonText } from './components/plan-text';
import { planSpanRefusal } from './core/plan-phrase';
import {
  createPlannedSessionWrites,
  type PlannedSessionSurface,
} from './primitives/create-planned-sessions';
import { PlanTimeDialog } from './views/plan-time-dialog';
import { planErrorText } from './views/shared/plan-error';

/** The task that typed time is planned on. */
export type PlanTimeTask = { id: string; name: string };

/**
 * The planned-session writes over the app's client and cache. They need no
 * running timer, so planning starts no timer read on surfaces outside time
 * tracking.
 */
function usePlanWrites() {
  const userId = useUserId();
  return createPlannedSessionWrites({
    client: getGraphqlSoupClient,
    cacheHost: getGraphqlCacheHost,
    viewerId: () => userId() ?? undefined,
  });
}

function PlanTimeHost(
  props: ManagedDialogProps & { task: PlanTimeTask }
): JSX.Element {
  const writes = usePlanWrites();
  return (
    <PlanTimeDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      taskName={props.task.name || t('timeTracking.untitledTask')}
      plan={(span) =>
        writes.plan(
          { taskId: props.task.id, startsAt: span.start, endsAt: span.end },
          'calendar.keyboard'
        )
      }
    />
  );
}

/** B on a task: the typed line that plans time on it. */
export function openPlanTime(task: PlanTimeTask): DialogHandle {
  return openDialog(PlanTimeHost, { task }, { key: `plan-time:${task.id}` });
}

type PlanSpan = { start: Date; end: Date };

/**
 * Plans a span on a task from a surface that shows its own failure: `plan`
 * resolves to the reason it did not land, or nothing once it has (or waits
 * offline), and `refusal` says why a span can't be planned before it is sent.
 */
export function usePlanSpan(surface: PlannedSessionSurface) {
  const writes = usePlanWrites();
  return {
    plan: async (
      taskId: string,
      span: PlanSpan
    ): Promise<string | undefined> => {
      const result = await writes.plan(
        { taskId, startsAt: span.start, endsAt: span.end },
        surface
      );
      return result.isErr() ? planErrorText(result.error) : undefined;
    },
    refusal: (span: PlanSpan): string | undefined => {
      const reason = planSpanRefusal(span.start, span.end, new Date());
      return reason ? planReasonText(reason) : undefined;
    },
  };
}
