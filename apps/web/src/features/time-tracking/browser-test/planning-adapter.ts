import { addMinutes, nextFriday, setHours, startOfDay } from 'date-fns';
import { ok } from 'neverthrow';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { nextPlanned } from '../core/planned-days';
import type { PlannedSession } from '../queries/planned-sessions';
import type { TimeWriteResult } from '../queries/write-result';

/** A write the fixture recorded, for the test to read. */
export type PlanningWrite =
  | { kind: 'plan'; startsAt: string; endsAt: string }
  | { kind: 'remove' | 'log'; id: string };

declare global {
  interface Window {
    __planningWrites?: PlanningWrite[];
  }
}

const QUEUED: TimeWriteResult = ok({ kind: 'queued' });

function session(id: string, start: Date, minutes: number): PlannedSession {
  return {
    __typename: 'GraphqlPlannedSession',
    id,
    taskId: 'task-1',
    startsAt: start.toISOString(),
    endsAt: addMinutes(start, minutes).toISOString(),
    minutes,
    createdAt: '2026-11-02T09:00:00.000Z',
    updatedAt: '2026-11-02T09:00:00.000Z',
    task: null,
  };
}

/** One session this morning, already started, and one on Friday at 10am. */
function initialSessions(): PlannedSession[] {
  if (new URLSearchParams(location.search).get('sessions') === '0') return [];
  const now = new Date();
  return [
    session('morning', setHours(startOfDay(now), 8), 60),
    session('friday', setHours(startOfDay(nextFriday(now)), 10), 60),
  ];
}

function record(write: PlanningWrite) {
  window.__planningWrites = [...(window.__planningWrites ?? []), write];
}

/** Stands in for the task's planned sessions and their writes, in memory. */
export function createTaskPlanning(taskId: Accessor<string | undefined>) {
  const [sessions, setSessions] = createSignal(initialSessions());
  const listed = (): readonly PlannedSession[] => (taskId() ? sessions() : []);
  const drop = (id: string) =>
    setSessions((current) => current.filter((item) => item.id !== id));
  const next = createMemo(() => {
    const upcoming = nextPlanned(listed(), new Date());
    return upcoming ? new Date(upcoming.startsAt) : undefined;
  });
  return {
    sessions: listed,
    next,
    plan: (span: { start: Date; end: Date }): Promise<TimeWriteResult> => {
      const startsAt = span.start.toISOString();
      const endsAt = span.end.toISOString();
      record({ kind: 'plan', startsAt, endsAt });
      const minutes = (span.end.getTime() - span.start.getTime()) / 60_000;
      setSessions((current) => [
        ...current,
        session(`planned-${crypto.randomUUID()}`, span.start, minutes),
      ]);
      return Promise.resolve(QUEUED);
    },
    remove: (planned: PlannedSession): Promise<TimeWriteResult> => {
      record({ kind: 'remove', id: planned.id });
      drop(planned.id);
      return Promise.resolve(QUEUED);
    },
    log: (planned: PlannedSession): Promise<TimeWriteResult> => {
      record({ kind: 'log', id: planned.id });
      drop(planned.id);
      return Promise.resolve(QUEUED);
    },
  };
}
