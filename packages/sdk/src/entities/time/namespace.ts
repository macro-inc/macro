import type { MacroClient } from '../../utils/client';
import {
  type PlannedSessionRange,
  type PlannedSessionRangeOptions,
  plannedSessionsBetween,
} from './planned-session';
import {
  readTimeExport,
  readTimeSummary,
  type TimeExport,
  type TimePeriodOptions,
  type TimeScopeOptions,
  type TimeSummary,
  type TimeSummaryOptions,
} from './report';
import { Timer } from './timer';

/**
 * Time logged and planned on tasks. Log, plan and read it on the task
 * (`task.logTime`, `task.planTime`, `task.timeEntries`,
 * `task.plannedSessions`, `task.timeLogged`, `task.startTimer`); this
 * namespace reads your running timer and your planned sessions over a span,
 * and adds up your own or your team's time over a period. A project's time is
 * on the project (`initiative.timeSummary`).
 *
 * @agent
 * Log time as the user only: there is no logging for someone else. Logging or
 * starting a timer needs edit access to the task. An entry is at most 24 hours
 * and its `date` is the day in the user's own calendar, so pass it whenever
 * their day can differ from UTC's. Only an entry's author can edit or remove
 * it (`NotTimeEntryAuthorError` otherwise); don't request access for that.
 * A timer past 8 hours is refused with `TimerOverLimitError` until the user
 * says when they stopped (`timer.stop({ endedAt })`), to log it all
 * (`logAll: true`, up to 24 hours) or to discard it. A timer stopped under
 * half a minute saves nothing, as a discard does. Starting a timer stops
 * and saves any timer already running, even on the same task, so read
 * `macro.time.timer()` before starting one. The task's Time logged property
 * is the sum of its entries and cannot be set directly. A 404 "time tracking
 * not found" when logging, planning, starting or stopping means time
 * tracking is not turned on for this user yet: the task exists, so tell them
 * and don't retry.
 * Totals and exports count only tasks the user can see, out of the Trash, so
 * a teammate's time on a task the user cannot see is left out; say so when
 * the user asks about someone's whole week. Days are the loggers' own
 * calendar days: pass `from` and `to` as the user's week or month. A summary
 * with `complete: false` stopped at 5,000 tasks; an export with it stopped
 * at 10,000 entries: offer a shorter period.
 * Plan time (`task.planTime`) when the user sets time aside for work still
 * ahead ("block 2 to 4 tomorrow for the report"); log time (`task.logTime`)
 * for work already done. When the user blocks or sets aside time "for"
 * something without calling it a meeting or naming anyone to invite, search
 * their tasks for that name first (`macro.tasks.search`): with one clear
 * match, plan a session on that task; with none, draft a calendar event as
 * you would otherwise; with several matches or only a weak one, ask which
 * task they mean, or whether they want an event. `planTime` returns the
 * session: `remove()` on it undoes the plan, and `task.plannedSessions()`
 * (or `macro.time.plannedSessions` over a span) finds it later. A planned
 * session is private to the user, is not logged time (Time logged,
 * summaries and exports leave it out), never changes the task's Start or
 * Due date, and may overlap anything. A time of
 * day the user gives is in their time zone unless they name another: build
 * the `Date` with that zone's UTC offset on that date. When the user did the
 * planned work, `session.log({ timeZone })` with their IANA zone turns a
 * started session into an entry of the same span, dated by their calendar
 * day (UTC's when the zone is left out); when they worked a different length, log what they say with
 * `task.logTime` and `remove()` the session. A timer started from a session
 * (`session.startTimer()`) replaces it with the entry once stopped after
 * half a minute or more. Completing or cancelling a task removes everyone's
 * sessions on it that have not started.
 */
export class TimeNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Your running timer, or `undefined` when none is running.
   *
   * @readonly
   */
  timer(): Promise<Timer | undefined> {
    return Timer.running(this.client);
  }

  /**
   * Your planned sessions overlapping a span of at most 62 days, on every
   * task you can see, earliest start first; `complete: false` means more
   * than 500 overlapped it.
   *
   * @readonly
   */
  plannedSessions(
    opts: PlannedSessionRangeOptions,
  ): Promise<PlannedSessionRange> {
    return plannedSessionsBetween(this.client, opts);
  }

  /**
   * Your own (`scope: 'mine'`) or your team's (`scope: 'team'`) time over a
   * period of at most 366 days, grouped by person, task or day, each group
   * optionally split by `thenBy`; only tasks you can see count.
   *
   * @example
   * ```ts
   * // This week's timesheet: tasks down the side, days across.
   * const week = await macro.time.summary({
   *   scope: 'mine',
   *   from: '2026-11-23',
   *   to: '2026-11-29',
   *   groupBy: 'task',
   *   thenBy: 'day',
   * });
   * ```
   *
   * @readonly
   */
  summary(opts: TimeSummaryOptions & TimeScopeOptions): Promise<TimeSummary> {
    return readTimeSummary(
      this.client,
      'macro.time.summary',
      { scope: opts?.scope },
      opts,
    );
  }

  /**
   * Your own (`scope: 'mine'`) or your team's (`scope: 'team'`) entries over a
   * period of at most 366 days as CSV text, at most 10,000 entries; only
   * tasks you can see count.
   *
   * @readonly
   */
  exportCsv(opts: TimePeriodOptions & TimeScopeOptions): Promise<TimeExport> {
    return readTimeExport(
      this.client,
      'macro.time.exportCsv',
      { scope: opts?.scope },
      opts,
    );
  }
}
