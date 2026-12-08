/** The steer area's settings: names, paths and waits, in one place. */
import { z } from 'zod';

/** The owner of the area's run directory: notes and running wakes, never committed (notes outlive a restart: the job runs again). */
export const owner = 'steer';

/** Under the run directory: one directory of notes per job. */
export const notesDirectory = 'notes';

/** Under the run directory: notes a job finished without taking, one directory per job. */
export const orphanedDirectory = 'orphaned';

/** Under the run directory: one file per running wake. */
export const runningDirectory = 'running';

/** Under the running directory: the jobs the runner is about to wake for, by a digest of their request. */
export const jobsDirectory = 'jobs';

/**
 * How long a message routed to a running job may wait for the job to take
 * it before a reply run answers too: the job may be inside one long tool
 * call.
 */
export const fallbackAfter = Temporal.Duration.from({ seconds: 60 });

/** The one-shot schedule that checks on a message passed on to a job, by its note's id. */
export const fallbackPrefix = 'steer-fallback-';

/** What that schedule carries: which note, for which job, of which message. */
export const FallbackCheck = z.object({
  jobId: z.string(),
  noteId: z.string(),
  channelId: z.string(),
  messageId: z.string(),
});
export type FallbackCheck = z.infer<typeof FallbackCheck>;

/** Spans: a note left for a running wake, and one delivered to it. */
export const spans = {
  add: 'agent.note.add',
  deliver: 'agent.note.deliver',
  /** A message passed on to a task that hadn't read it in time, so a reply run answers too. */
  fallback: 'agent.note.fallback',
  /** Messages a finished task never read, handed to a task of their own. */
  orphaned: 'agent.note.orphaned',
} as const;
