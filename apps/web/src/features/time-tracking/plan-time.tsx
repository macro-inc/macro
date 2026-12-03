import { type DialogHandle, type ManagedDialogProps, openDialog } from '@ui';
import type { JSX } from 'solid-js';
import {
  createPlannedSessionWrites,
  type PlannedSessionSurface,
} from './primitives/create-planned-sessions';
import { useTimeTrackingCapabilities } from './time-tracking-provider';
import { PlanTimeDialog } from './views/plan-time-dialog';
import { planErrorText } from './views/shared/plan-error';

/** The task that typed time is planned on. */
export type PlanTimeTask = { id: string; name: string };

function PlanTimeHost(
  props: ManagedDialogProps & { task: PlanTimeTask }
): JSX.Element {
  const writes = createPlannedSessionWrites(useTimeTrackingCapabilities());
  return (
    <PlanTimeDialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      taskName={props.task.name}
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

/**
 * Plans a span on a task from a surface that shows its own failure: resolves
 * to the reason it did not land, or nothing once it has (or waits offline).
 */
export function usePlanSpan(surface: PlannedSessionSurface) {
  const writes = createPlannedSessionWrites(useTimeTrackingCapabilities());
  return async (
    taskId: string,
    span: { start: Date; end: Date }
  ): Promise<string | undefined> => {
    const result = await writes.plan(
      { taskId, startsAt: span.start, endsAt: span.end },
      surface
    );
    return result.isErr() ? planErrorText(result.error) : undefined;
  };
}
