import type {
  ListedRoutineUsage,
  RoutineUsageSummary,
  RunUsage,
} from '@service-scheduled-action/generated/schemas';
import type { Accessor } from 'solid-js';
import type { UsageUnit, UsageWindow } from '../core/usage';

/** A usage read: waiting, failed, or what it said. */
export type UsageRead<T> =
  | { status: 'pending' }
  | { status: 'unavailable' }
  | { status: 'ready'; value: T };

/**
 * What a routine and its runs spent on AI, for its owner. Present only while
 * routine usage is on; without it the routine shows no usage.
 */
export type RoutineUsage = {
  /** How usage reads on the viewer's plan; undefined while the plan loads. */
  unit: Accessor<UsageUnit | undefined>;
  /** Where the billing period started, which "This cycle" reads from. */
  periodStart: Accessor<string | undefined>;
  /**
   * What the routine, and the routines it created, spent in `window`, by
   * day in the viewer's time zone. Reads under the caller's owner.
   */
  summary(
    window: Accessor<UsageWindow>
  ): Accessor<UsageRead<RoutineUsageSummary>>;
  /** What one of its runs spent. Reads under the caller's owner. */
  run(runId: Accessor<string>): Accessor<UsageRead<RunUsage>>;
};

/** What each routine in a list spent in the last 30 days, for its owner. */
export type RoutinesUsage = {
  unit: Accessor<UsageUnit | undefined>;
  /**
   * What the routine spent, the routines it created included; null when it
   * spent nothing or isn't the viewer's.
   */
  routine(id: string): UsageRead<ListedRoutineUsage | null>;
};
