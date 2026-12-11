import type {
  PlannedSessionCursor,
  PlannedSession as PlannedSessionRecord,
} from '../../../generated/storage/types.gen';
import { iterate, MacroError, paginate } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { MacroEntity } from '../entity';
import { Task } from '../tasks/task';
import { unwrapTime } from './errors';
import {
  type StartTimerOptions,
  startTimer,
  type TimerStart,
} from './task-time';
import { TimeEntry } from './time-entry';

/** A block of time to set aside on a task. */
export interface PlanTimeOptions {
  /** When the work is to start, kept to the minute. */
  start: Date;
  /** When it is to end, 1 minute to 24 hours after `start`. */
  end: Date;
  /** A UUID you generate; resend the same key and span to retry without planning twice. */
  idempotencyKey?: string;
}

/** How to page your planned sessions on a task. */
export interface PlannedSessionsOptions {
  /** Sessions per request, 1 to 200; 50 when omitted. */
  pageSize?: number;
  /** Yield at most this many sessions in all. */
  maxItems?: number;
}

/** The span `macro.time.plannedSessions` reads. */
export interface PlannedSessionRangeOptions {
  /** The span's first instant. */
  from: Date;
  /** The instant after its last, at most 62 days after `from`. */
  to: Date;
}

/** Your planned sessions over a span. */
export interface PlannedSessionRange {
  /** The sessions overlapping the span, earliest start first. */
  sessions: PlannedSession[];
  /** `false` when more than 500 overlapped the span: only the first 500 came back. */
  complete: boolean;
}

/** Throws unless `first` and `last` are dates, the second after the first. */
function checkSpan(
  method: string,
  [firstName, first]: [string, unknown],
  [lastName, last]: [string, unknown],
): void {
  if (
    !(first instanceof Date) ||
    !(last instanceof Date) ||
    Number.isNaN(first.getTime()) ||
    Number.isNaN(last.getTime())
  )
    throw new MacroError(
      `${method}: \`${firstName}\` and \`${lastName}\` are Date objects, not ${String(first)} and ${String(last)}.`,
    );
  if (last <= first)
    throw new MacroError(
      `${method}: \`${lastName}\` must come after \`${firstName}\`.`,
    );
}

/** Where `session.move` puts a session. */
export interface MoveSessionOptions {
  /** The new start, kept to the minute. */
  start: Date;
  /** The new end, 1 minute to 24 hours after `start`. */
  end: Date;
}

/** How `session.log` logs a session. */
export interface LogSessionOptions {
  /**
   * IANA time zone (`Europe/Paris`) whose calendar day the entry takes, from
   * the session's start; UTC when omitted.
   */
  timeZone?: string;
  /** What the time was spent on, up to 2000 characters. */
  note?: string;
}

/**
 * A block of time you set aside to work on a task. It is private to you,
 * never counts as time logged and never changes the task's dates; `log` it
 * once it has started, or start a timer from it, to turn it into an entry.
 * `remove()` undoes the plan; `task.plannedSessions()` and
 * `macro.time.plannedSessions` find it again later.
 */
export class PlannedSession extends MacroEntity<PlannedSessionRecord> {
  /** A handle to one of your planned sessions by id. Details load on first access. */
  static byId(client: MacroClient, id: string): PlannedSession {
    return new PlannedSession(client, id);
  }

  /** @internal A session the API returned. */
  static from(
    client: MacroClient,
    record: PlannedSessionRecord,
  ): PlannedSession {
    return new PlannedSession(client, record.id, record);
  }

  protected async fetch(): Promise<PlannedSessionRecord> {
    return unwrapTime(
      await this.client.storage.getPlannedSession({
        path: { session_id: this.id },
      }),
    );
  }

  /** The task the work is planned on. */
  readonly task = this.mappedField('taskId', (id) =>
    Task.byId(this.client, id),
  );

  /** When the work is planned to start (RFC 3339). */
  readonly startsAt = this.field('startsAt');

  /** When it is planned to end (RFC 3339). */
  readonly endsAt = this.field('endsAt');

  /** Length in whole minutes. */
  readonly minutes = this.field('minutes');

  /** When it was planned (RFC 3339). */
  readonly createdAt = this.field('createdAt');

  /** When it last moved (RFC 3339). */
  readonly updatedAt = this.field('updatedAt');

  /**
   * Move or resize the session: give its new `start` and `end`, both in the
   * user's time zone when they name a time of day.
   *
   * @experimental enable-time-tracking
   * @write
   * @idempotent
   */
  async move(opts: MoveSessionOptions): Promise<this> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'plannedSession.move takes an options object, { start, end }.',
      );
    rejectUnknownOptions('plannedSession.move', opts, {
      start: true,
      end: true,
    });
    checkSpan('plannedSession.move', ['start', opts.start], ['end', opts.end]);
    const record = unwrapTime(
      await this.client.storage.updatePlannedSession({
        path: { session_id: this.id },
        body: {
          startsAt: opts.start.toISOString(),
          endsAt: opts.end.toISOString(),
        },
      }),
    );
    this.detail.set(record);
    return this;
  }

  /**
   * Remove the session, undoing `task.planTime`. No logged time changes.
   *
   * @experimental enable-time-tracking
   * @destructive
   * @idempotent
   */
  async remove(): Promise<void> {
    unwrapTime(
      await this.client.storage.deletePlannedSession({
        path: { session_id: this.id },
      }),
    );
    this.detail.clear();
  }

  /**
   * Log the session as time spent once it has started, passing the user's
   * `timeZone` so the entry takes their calendar day (UTC's otherwise): an
   * entry with its span and length replaces it. Needs edit access to the
   * task. Logging it again returns the same entry.
   *
   * @experimental enable-time-tracking
   * @write
   * @idempotent
   */
  async log(opts: LogSessionOptions = {}): Promise<TimeEntry> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'plannedSession.log takes an options object, { timeZone, note }.',
      );
    rejectUnknownOptions('plannedSession.log', opts, {
      timeZone: true,
      note: true,
    });
    const { entry } = unwrapTime(
      await this.client.storage.logPlannedSession({
        path: { session_id: this.id },
        body: { timeZone: opts.timeZone, note: opts.note },
      }),
    );
    this.detail.clear();
    return TimeEntry.from(this.client, entry);
  }

  /**
   * Start your timer on the session's task, working from this session: the
   * entry the timer saves when stopped replaces the session. Otherwise as
   * `task.startTimer`, which stops and saves any timer already running.
   *
   * @experimental enable-time-tracking
   * @write
   */
  async startTimer(opts?: StartTimerOptions): Promise<TimerStart> {
    return startTimer(this.client, await this.task(), opts, this.id);
  }
}

/** @internal `task.planTime`. */
export async function planTime(
  client: MacroClient,
  task: Task,
  opts: PlanTimeOptions,
): Promise<PlannedSession> {
  if (typeof opts !== 'object' || opts === null)
    throw new MacroError(
      'task.planTime takes an options object, { start, end }.',
    );
  rejectUnknownOptions('task.planTime', opts, {
    start: true,
    end: true,
    idempotencyKey: true,
  });
  checkSpan('task.planTime', ['start', opts.start], ['end', opts.end]);
  const record = unwrapTime(
    await client.storage.planTime({
      path: { task_id: task.id },
      body: {
        id: opts.idempotencyKey,
        startsAt: opts.start.toISOString(),
        endsAt: opts.end.toISOString(),
      },
    }),
  );
  return PlannedSession.from(client, record);
}

/** @internal `task.plannedSessions`. */
export function plannedSessions(
  client: MacroClient,
  task: Task,
  opts?: PlannedSessionsOptions,
): AsyncGenerator<PlannedSession> {
  return iterate('task.plannedSessions', opts, { pageSize: true }, () =>
    paginate<PlannedSession, PlannedSessionCursor>(async (cursor) => {
      const page = unwrapTime(
        await client.storage.listTaskPlannedSessions({
          path: { task_id: task.id },
          query: {
            limit: opts?.pageSize,
            cursorStartsAt: cursor?.startsAt,
            cursorId: cursor?.id,
          },
        }),
      );
      return {
        items: page.sessions.map((session) =>
          PlannedSession.from(client, session),
        ),
        nextCursor: page.nextCursor,
      };
    }),
  );
}

/** @internal `macro.time.plannedSessions`. */
export async function plannedSessionsBetween(
  client: MacroClient,
  opts: PlannedSessionRangeOptions,
): Promise<PlannedSessionRange> {
  if (typeof opts !== 'object' || opts === null)
    throw new MacroError(
      'macro.time.plannedSessions takes an options object, { from, to }.',
    );
  rejectUnknownOptions('macro.time.plannedSessions', opts, {
    from: true,
    to: true,
  });
  checkSpan('macro.time.plannedSessions', ['from', opts.from], ['to', opts.to]);
  const { sessions, complete } = unwrapTime(
    await client.storage.listPlannedSessions({
      query: { from: opts.from.toISOString(), to: opts.to.toISOString() },
    }),
  );
  return {
    sessions: sessions.map((session) => PlannedSession.from(client, session)),
    complete,
  };
}
