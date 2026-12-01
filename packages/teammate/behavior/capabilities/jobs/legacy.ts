/**
 * Jobs from before digests: a one-off schedule `later-<id>` whose data held
 * the run's request, and a record under the later area's run directory
 * (`task.json`, `run.json`). The first boot of a version with digests moves
 * each one that isn't over into a digest, in its place in line, and the old
 * schedules and records go. Pure: the IO is the caller's.
 */
import { z } from 'zod';
import {
  created,
  type Delivery,
  Delivery as DeliverySchema,
  type Digest,
} from './digest.ts';

/** The old record's `task.json`, as far as a digest needs it. */
export const LegacyTask = z.object({
  id: z.string(),
  label: z.string(),
  channelId: z.string().optional(),
  root: z.string().optional(),
  queuedAt: z.string(),
  ack: DeliverySchema.optional(),
});
export type LegacyTask = z.infer<typeof LegacyTask>;

/** The old record's `run.json`, as far as a digest needs it. */
export const LegacyRun = z.object({
  status: z.enum(['running', 'finished']),
});
export type LegacyRun = z.infer<typeof LegacyRun>;

/** A one-off schedule's data, as the old hand-over wrote it. */
export const LegacyData = z.object({
  wake: z.string(),
  traceparent: z.string().optional(),
});

/** An old record's place in line, if it can be read: one that can't keeps the job, queued now. */
const queuedAtOf = (
  task: LegacyTask | undefined
): Temporal.Instant | undefined => {
  if (task === undefined) return undefined;
  try {
    return Temporal.Instant.from(task.queuedAt);
  } catch {
    return undefined;
  }
};

/**
 * The digest for an old job, or undefined if it is over or can't be read.
 * One that had started was cut off by the update's restart: it goes back in
 * line with that run counted, to pick up where it was.
 */
export const fromLegacy = ({
  name,
  why,
  data,
  task,
  run,
  now,
}: {
  readonly name: string;
  readonly why: string | undefined;
  readonly data: unknown;
  readonly task: LegacyTask | undefined;
  readonly run: LegacyRun | undefined;
  readonly now: Temporal.Instant;
}): Digest | undefined => {
  if (run?.status === 'finished') return undefined;
  const parsed = LegacyData.safeParse(data);
  if (!parsed.success) return undefined;
  const label = task?.label ?? why ?? name;
  const digest = created({
    id: name,
    label: label.trim() === '' ? name : label,
    request: parsed.data.wake,
    ...(task?.channelId === undefined
      ? {}
      : {
          asker: {
            channelId: task.channelId,
            ...(task.root === undefined ? {} : { root: task.root }),
          },
        }),
    now,
    ...(queuedAtOf(task) === undefined ? {} : { queuedAt: queuedAtOf(task) }),
    ...(parsed.data.traceparent === undefined
      ? {}
      : { traceparent: parsed.data.traceparent }),
  });
  const ack: Delivery | undefined = task?.ack;
  return {
    ...digest,
    ...(ack === undefined ? {} : { ack }),
    attempts: run?.status === 'running' ? 1 : 0,
  };
};
