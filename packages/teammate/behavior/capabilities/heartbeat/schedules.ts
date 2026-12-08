/**
 * What the agent runs on a clock. The scheduler is lib's; this is what the
 * heartbeat adds to it: the standing schedules, and schedules that act by
 * themselves from their `data` (a line to the owner, a wake with a request, a
 * watch on a file), so a reminder needs no handler written for its name.
 */
import type {
  Fired,
  Schedule,
  Schedules,
} from '@macro-inc/muppet/utilities/schedules';
import { z } from 'zod';
import reflectWake from '../../../skills/reflect-week/wake.md' with {
  type: 'text',
};
import { fill } from '../../prompt/fill.ts';

/** The heartbeat: every 30 minutes. */
export const tick = 'tick';
/**
 * The check for a restart onto a new HEAD (a landing, say): every minute, set only
 * while a restart is pending (`idle-restart.ts`), so it is no standing work.
 */
export const restartCheck = 'restart-check';
export const restartCheckSchedule: Schedule = {
  every: '1m',
  internal: true,
  why: 'restart onto a new HEAD (code that landed, say) once no wake, job or call is running',
};
/** The weekly reflection: Friday afternoon, in the agent's time zone. */
export const reflection = 'reflect-week';
/** How often the agent asks whether its owner wants a self change reverted. */
export const revertsSchedule = 'self-reverts';
/** The schedules that must exist for the agent to run. */
export const standing: Readonly<Record<string, Schedule>> = {
  [revertsSchedule]: {
    every: '10m',
    internal: true,
    why: "act on the owner's requests, from the Activity tab, to revert a change the agent made to its own layer",
  },
  [reflection]: {
    rule: 'FREQ=WEEKLY;BYDAY=FR;BYHOUR=16;BYMINUTE=0',
    internal: true,
    why: 'the weekly reflection: look back on the week with the reflect-week skill, and propose what to change',
    data: { wake: fill(reflectWake) },
  },
  [tick]: {
    rule: 'FREQ=HOURLY;BYMINUTE=1,31',
    // A tick missed while the agent was down still runs once when it is back.
    catchUp: true,
    internal: true,
    why: "the heartbeat: commit and check the agent's repository, prune, and wake the agent when what it watches changed",
  },
};

/**
 * Makes sure one of the runtime's own schedules exists and is marked
 * `internal`, so the status line never offers it as what is next. A missing
 * one is added as `schedule`. A schedule is state, not code, so the agent can
 * change its own: one that exists keeps its timing and pause, or a restart
 * would undo the change; one from before the mark existed is only marked.
 */
export const ensureInternal = async (
  schedules: Pick<Schedules, 'list' | 'set' | 'pause'>,
  name: string,
  schedule: Schedule
): Promise<void> => {
  const current = (await schedules.list()).find((each) => each.name === name);
  if (current?.schedule.internal === true) return;
  const set = await schedules.set(name, {
    ...(current?.schedule ?? schedule),
    internal: true,
  });
  if (set.kind === 'invalid') throw new Error(set.error);
  // Setting resumes it: one the agent paused stays paused.
  if (current?.paused) await schedules.pause(name);
};

/** Adds each standing schedule that isn't there, marked `internal` (`ensureInternal`). */
export const ensureSchedules = async (
  schedules: Pick<Schedules, 'list' | 'set' | 'pause'>
): Promise<void> => {
  for (const [name, schedule] of Object.entries(standing))
    await ensureInternal(schedules, name, schedule);
};

/** What a schedule's `data` may say it does when it fires. */
export const Act = z.object({
  /** DM the owner this line. No model runs. */
  dmOwner: z.string().min(1).optional(),
  /** Wake the agent with this request. */
  wake: z.string().min(1).optional(),
  /** Do nothing until this file exists; then act once, and remove the schedule. */
  ifFile: z.string().min(1).optional(),
  /**
   * The wake owes the owner a DM: it is done only once it has posted one in
   * their DM. One that ends without is woken again, up to `tries` wakes in
   * all; after the last, the owner is sent `fallback` with no model.
   */
  owesOwnerDm: z
    .object({
      fallback: z.string().min(1),
      tries: z.number().int().min(1),
      /** Which try this firing is, from 1. */
      attempt: z.number().int().min(1),
      /** A file written, with the time, once the owner has the DM (from the wake or the fallback). */
      deliveredFile: z.string().min(1).optional(),
    })
    .optional(),
  /** The trace whatever set the schedule ran in (W3C `traceparent`): a wake joins it. */
  traceparent: z
    .string()
    .regex(/^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/)
    .optional()
    .catch(undefined),
});
export type Act = z.infer<typeof Act>;

export type Action =
  /** The firing isn't one of these, or its file isn't there yet. */
  | { readonly kind: 'none' }
  | {
      readonly kind: 'dm' | 'wake';
      readonly text: string;
      /** The trace a wake joins, if whatever set the schedule recorded one. */
      readonly traceparent?: string;
      /** The schedule is a watch that has now seen its file: it ends itself once it has acted. */
      readonly thenRemove: boolean;
      /** A wake that is done only once it has DMed the owner. */
      readonly owesOwnerDm?: NonNullable<Act['owesOwnerDm']>;
    };

/** The file a schedule's data waits on, if it is a watch. */
export const watchedFile = (data: Fired['data']): string | undefined => {
  const act = Act.safeParse(data);
  return act.success ? act.data.ifFile : undefined;
};

/** The file a firing waits on, if it is a watch. */
export const watched = ({ data }: Fired): string | undefined =>
  watchedFile(data);

/** What a firing does by itself, given whether the file it watches (if any) exists. */
export const actionOf = ({ data }: Fired, fileExists: boolean): Action => {
  const act = Act.safeParse(data);
  if (!act.success) return { kind: 'none' };
  const { dmOwner, wake, ifFile, traceparent, owesOwnerDm } = act.data;
  if (ifFile !== undefined && !fileExists) return { kind: 'none' };
  const thenRemove = ifFile !== undefined;
  if (dmOwner !== undefined) return { kind: 'dm', text: dmOwner, thenRemove };
  if (wake !== undefined)
    return {
      kind: 'wake',
      text: wake,
      thenRemove,
      ...(traceparent === undefined ? {} : { traceparent }),
      ...(owesOwnerDm === undefined ? {} : { owesOwnerDm }),
    };
  return { kind: 'none' };
};
