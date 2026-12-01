/** The steer area's settings: names, paths and waits, in one place. */

/** The owner of the area's run directory: notes and running wakes, never committed. */
export const owner = 'steer';

/** Under the run directory: one directory of notes per running wake. */
export const notesDirectory = 'notes';

/** Under the run directory: notes a wake ended without taking, one directory per wake. */
export const orphanedDirectory = 'orphaned';

/** Under the run directory: one file per running wake. */
export const runningDirectory = 'running';

/**
 * How long a message routed to a running job may wait for the job to take
 * it before a reply run answers too: the job may be inside one long tool
 * call.
 */
export const fallbackMs = 60_000;

/** Spans: a note left for a running wake, and one delivered to it. */
export const spans = {
  add: 'agent.note.add',
  deliver: 'agent.note.deliver',
  /** A message passed on to a task that hadn't read it in time, so a reply run answers too. */
  fallback: 'agent.note.fallback',
} as const;
