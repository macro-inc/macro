import { type SessionWindow, spanOverlaps } from './session-windows';

/** An entry with the span that places it on a time grid, and its task when read. */
export type LoggedBlock<E, T> = {
  entry: E;
  start: Date;
  end: Date;
  task: T | undefined;
};

function uniqueById<T extends { id: string }>(items: readonly T[]): T[] {
  const byId = new Map<string, T>();
  for (const item of items) if (!byId.has(item.id)) byId.set(item.id, item);
  return [...byId.values()];
}

/**
 * Sessions of a page from the windows covering it: each once (a session
 * across a window edge is in both), and only those overlapping the page.
 */
export function sessionsInRange<
  S extends { id: string; startsAt: string; endsAt: string },
>(windows: readonly (readonly S[])[], range: SessionWindow): S[] {
  return uniqueById(windows.flat()).filter((session) =>
    spanOverlaps(
      { start: new Date(session.startsAt), end: new Date(session.endsAt) },
      range
    )
  );
}

/**
 * Entries of a page with their tasks, each once. An entry typed as a length
 * alone has no place on a time grid and is left out.
 */
export function loggedBlocksInRange<
  E extends {
    id: string;
    taskId: string;
    startedAt: string | null;
    endedAt: string | null;
  },
  T extends { id: string },
>(
  windows: readonly { entries: readonly E[]; tasks: readonly T[] }[],
  range: SessionWindow
): LoggedBlock<E, T>[] {
  const tasks = new Map(
    windows.flatMap((read) => read.tasks).map((task) => [task.id, task])
  );
  const blocks: LoggedBlock<E, T>[] = [];
  for (const entry of uniqueById(windows.flatMap((read) => read.entries))) {
    if (!entry.startedAt || !entry.endedAt) continue;
    const span = {
      start: new Date(entry.startedAt),
      end: new Date(entry.endedAt),
    };
    if (!spanOverlaps(span, range)) continue;
    blocks.push({ entry, ...span, task: tasks.get(entry.taskId) });
  }
  return blocks;
}

/**
 * Which of a page's reads a time-tracking hint makes stale: sessions when the
 * hint says so, logged time when the timer or a task's entries changed.
 */
export function readsStaleAfter(change: {
  timer: boolean;
  taskId: string | null;
  plannedSessions?: boolean;
}): { planned: boolean; logged: boolean } {
  return {
    planned: change.plannedSessions === true,
    logged: change.timer || change.taskId !== null,
  };
}
