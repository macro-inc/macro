import { fireAndForget } from '@core/util/fireAndForget';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import type {
  CacheHost,
  CalendarLinkWatermarkWire,
} from '@graphql-cache/index';
import { type Span, Telemetry } from '@macro-inc/observability';
import {
  CalendarChangesDocument,
  type CalendarChangesQuery,
  CalendarListRefreshDocument,
} from '@service-storage/graphql/generated/graphql';
import { ResultAsync } from 'neverthrow';
import { fetchCached } from './network';
import { calendarCacheAnswered, calendarDirectAnswers } from './readiness';

export type CalendarChangesPage =
  CalendarChangesQuery['user']['calendarChanges'];

/** Fetches one delta page and resolves once its records are cached. */
export type FetchCalendarChanges = (
  since: CalendarLinkWatermarkWire[]
) => Promise<CalendarChangesPage>;

export type CalendarStaleReason =
  | 'poke'
  | 'start'
  | 'reconnect'
  | 'online'
  | 'visible'
  | 'generation'
  | 'syncing'
  | 'continue'
  | 'fallback';

/**
 * What started a delta pass, recorded on its span: a scheduled reason, a
 * change notice (a `refresh_calendar` poke or a write settling), a read
 * catching up, or a failed pass's retry.
 */
export type CalendarDeltaTrigger =
  | CalendarStaleReason
  | 'notice'
  | 'read'
  | 'retry';

export interface CalendarSyncControllerOptions {
  fetchChanges?: FetchCalendarChanges;
  /** Refetches the calendar list after calendars or links change. */
  refetchCalendars?: () => Promise<unknown>;
  /** Called once a delta has dropped the cached calendar. */
  onReset?: () => void;
  /** Called after a pass read the server to the end of the change log, for the browser's other tabs to hear of it. */
  onPassCompleted?: () => void;
  /** Added to the fallback interval each time it is armed; random below `FALLBACK_OFFSET_MS` by default. */
  fallbackOffsetMs?: () => number;
  debounceMs?: number;
}

/** An empty viewport reads only the stored watermark and freshness. */
const SYNC_STATE_RANGE = { startMs: 0, endMs: 0, startDay: 0, endDay: 0 };
const DEFAULT_DEBOUNCE_MS = 250;
/** Bounds one run; a scheduled run continues from the advanced watermark. */
const MAX_DELTA_PAGES = 50;
/** First wait before a failed run is retried; each further retry doubles it. */
export const DELTA_RETRY_BASE_MS = 2_000;
/** Retries after a failed run; later failures wait for the next pass. */
export const MAX_DELTA_RETRIES = 3;
/** The longest a failed run's backoff holds the next pass. */
export const DELTA_RETRY_MAX_MS = 30_000;
/**
 * How long after the last pass another runs while calendar events are on
 * screen, so a change whose notice never arrived shows within it: the
 * interval of the REST calendar list's Outlook poll.
 */
export const FALLBACK_DELTA_MS = 30_000;
/**
 * The most a fallback interval is lengthened, drawn afresh each time it is
 * armed, so that of two tabs armed together one usually fires first and the
 * other hears of its pass in time, and two that fire together do not keep
 * doing so.
 */
export const FALLBACK_OFFSET_MS = 5_000;

/**
 * What a read about to answer from the cache did first. `current`: the cache
 * held everything already shown and every change it was told of, so nothing
 * ran. `held`: a delta ran, or a
 * running one was joined, and brought the cache forward. `retried`: as
 * `held`, with a retry of a failed delta. `behind`: the cache could not be
 * brought forward (the delta failed or stopped short, or a failed one's retry
 * is backing off or used up), so it may be older than what the server showed or
 * than a change it was told of.
 */
export type CalendarCatchUp = 'current' | 'held' | 'retried' | 'behind';

/**
 * Why a delta dropped the cached calendar: the watermark fell behind the
 * server's retention, the server lists a link the cache never tracked, or
 * the cache tracked no link and now one is visible.
 */
type CalendarResetReason = 'retention' | 'new_link' | 'first_link';

type DeltaSpan = Pick<Span, 'setAttr' | 'error'>;

const eventKey = (id: string) => `GraphqlCalendarEvent:${id}`;
const occurrenceKey = (id: string) => `GraphqlCalendarOccurrence:${id}`;
const calendarKey = (id: string) => `GraphqlCalendar:${id}`;

type LinkWatermark = { linkId: string; seq: string };

/**
 * Whether a first page changes nothing a fresh cache holds, so committing it
 * would rewrite the same state and only make every view read again.
 */
function changesNothing(
  page: CalendarChangesPage,
  since: readonly LinkWatermark[],
  to: readonly LinkWatermark[]
): boolean {
  if (
    page.hasMore ||
    page.events.length > 0 ||
    page.deletedEventIds.length > 0 ||
    page.calendars.length > 0 ||
    page.deletedCalendarIds.length > 0 ||
    since.length !== to.length
  )
    return false;
  const held = new Map(since.map((link) => [link.linkId, link.seq]));
  return to.every((link) => held.get(link.linkId) === link.seq);
}

export const fetchCalendarChanges: FetchCalendarChanges = async (since) =>
  (await fetchCached(CalendarChangesDocument, { input: { since } })).user
    .calendarChanges;

// An in-flight Calendars cache read can satisfy a second request with the
// same operation key. The refresh has its own key and writes the same field.
export const refetchCalendarList = () =>
  fetchCached(CalendarListRefreshDocument, {});

/**
 * Keeps cached calendar data current. Every poke, reconnect, or other
 * staleness signal runs `calendarChanges` from the stored watermark: each
 * page's records are written, then one commit replaces the changed events'
 * occurrence sets, deletes what the server deleted, and advances the
 * watermark. Without a stored watermark there is nothing to bring forward;
 * page fetches establish it. An empty one means rows were cached while no
 * inbox was visible: the server is asked for its watermark, and the cache
 * resets once it lists a link. A link the stored watermark lacks is never
 * adopted from a page, so the delta leaves it out and the server resets.
 *
 * A covered week is only as current as the last run, while a viewport the
 * server answered directly shows it as it is, and a change notice (a poke, a
 * write settling) says the server holds something the cache may not. Reads
 * therefore ask `catchUp` before answering from the cache: after a direct
 * answer or a notice, a run that read the server after it has to finish
 * first. A failed run is retried on its own a few times with backoff.
 *
 * A notice can be lost, so while `pollWhile`'s condition holds a pass also
 * runs `FALLBACK_DELTA_MS` (plus a random offset) after the last one
 * started, whatever started it. Tabs of a browser share the cache, so a pass
 * another tab completed counts too (`passRanElsewhere`) while this tab is
 * caught up: one fallback pass runs per browser, not per tab.
 */
export class CalendarSyncController {
  private running: Promise<void> | undefined;
  private rerun = false;
  private rerunTrigger: CalendarDeltaTrigger | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private timerTrigger: CalendarDeltaTrigger | undefined;
  private disposed = false;
  // Change notices this tab received; with the page's direct answers, the
  // reasons the cache may be older than the server.
  private changeNotices = 0;
  // Those reasons counted before the last complete run read the server, and
  // before the running pass did, once it has.
  private appliedNotices = 0;
  private passNotices: number | undefined;
  private failures = 0;
  private retryAt = 0;
  private retryTimer: ReturnType<typeof setTimeout> | undefined;
  private retrying = false;
  private fallbackDue: (() => boolean) | undefined;
  private fallbackTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly fetchChanges: FetchCalendarChanges;
  private readonly refetchCalendars: () => Promise<unknown>;
  private readonly onReset: () => void;
  private readonly onPassCompleted: () => void;
  private readonly fallbackOffset: () => number;
  private readonly debounceMs: number;

  constructor(
    private readonly host: Pick<CacheHost, 'calendarRange' | 'calendarCommit'>,
    options: CalendarSyncControllerOptions = {}
  ) {
    this.fetchChanges = options.fetchChanges ?? fetchCalendarChanges;
    this.refetchCalendars = options.refetchCalendars ?? refetchCalendarList;
    this.onReset = options.onReset ?? (() => {});
    this.onPassCompleted = options.onPassCompleted ?? (() => {});
    this.fallbackOffset =
      options.fallbackOffsetMs ?? (() => Math.random() * FALLBACK_OFFSET_MS);
    this.debounceMs = options.debounceMs ?? DEFAULT_DEBOUNCE_MS;
  }

  /** Whether this controller keeps `host`'s calendar cache in sync. */
  syncs(host: object): boolean {
    return this.host === host;
  }

  /** Whether the cache has answered a calendar read, so a run cannot stall on cache startup. */
  answering(): boolean {
    return calendarCacheAnswered(this.host);
  }

  /**
   * Schedules one debounced delta run, recorded as started by the last reason,
   * no sooner than a failed run's backoff ends: a cache that keeps restarting
   * signals on every restart. Coming online ends the backoff.
   */
  markStale(reason: CalendarStaleReason): void {
    if (reason === 'online') this.retryAt = 0;
    this.schedule(reason);
  }

  /**
   * Another tab of this browser completed a pass, which brought the shared
   * cache forward, so this tab's fallback waits its full interval again.
   * Unless this tab needs a pass of its own: one tab's pass does not catch up
   * another's direct answers and notices, nor end its failures.
   */
  passRanElsewhere(): void {
    if (this.failures > 0 || !this.caughtUp()) return;
    this.armFallback();
  }

  /**
   * Runs a pass this tab's fallback interval after the last one started here
   * or in another tab whenever `due` holds then, and checks again that much
   * later when it does not.
   */
  pollWhile(due: () => boolean): void {
    this.fallbackDue = due;
    this.armFallback();
  }

  /**
   * Records that the server changed something the cache may not hold yet,
   * such as an event deleted in another browser. Until a run that read the
   * server afterwards completes, reads bring the cache forward first, and go
   * to the server when it cannot be.
   */
  noticeChange(): void {
    this.changeNotices += 1;
  }

  /**
   * Whether the cache holds at least what any viewport already showed and
   * every change it was told of: the last complete run read the server after
   * every direct answer and notice. A cache that neither has overtaken is
   * current, even when a run failed.
   */
  caughtUp(): boolean {
    return this.appliedNotices >= this.notices();
  }

  /**
   * Whether the cache is caught up, or will be once the running pass ends
   * unless it fails: that pass reads the server after every direct answer and
   * notice so far, or runs again to. A read now waits at most for that pass
   * and starts no other.
   */
  willBeCaughtUp(): boolean {
    if (this.caughtUp()) return true;
    // A disposed controller reads no further page and runs no queued pass.
    if (this.disposed || !this.running) return false;
    const pass = this.passNotices;
    return this.rerun || pass === undefined || pass >= this.notices();
  }

  /**
   * Brings the cache forward before a read answers from it, when it may be
   * older than what is on screen. A running pass is joined, and run again
   * only if it read the server before the latest direct answer or notice.
   * After a failed run, a new one starts only once its backoff has passed
   * and retries remain; otherwise the read is `behind`.
   */
  async catchUp(): Promise<CalendarCatchUp> {
    if (this.disposed || this.caughtUp()) return 'current';
    let run: Promise<void>;
    if (this.running) {
      const pass = this.passNotices;
      if (pass !== undefined && pass < this.notices())
        this.requestRerun('read');
      run = this.running;
    } else {
      if (this.failures > 0) {
        if (!this.retryDue()) return 'behind';
        this.retrying = true;
      }
      run = this.run('read');
    }
    const outcome = this.retrying ? 'retried' : 'held';
    const ran = await ResultAsync.fromPromise(run, (error) => error);
    if (ran.isErr() || this.disposed || !this.caughtUp()) return 'behind';
    return outcome;
  }

  /**
   * Applies every change after the stored watermark, for a change notice. A
   * call during a run joins it and makes it run once more, so the caller sees
   * its change.
   */
  runDelta(): Promise<void> {
    return this.run('notice');
  }

  dispose(): void {
    this.disposed = true;
    this.clearScheduled();
    this.clearRetry();
    if (this.fallbackTimer !== undefined) clearTimeout(this.fallbackTimer);
    this.fallbackTimer = undefined;
  }

  private run(trigger: CalendarDeltaTrigger): Promise<void> {
    if (this.disposed) return Promise.resolve();
    if (this.running) {
      this.requestRerun(trigger);
      return this.running;
    }
    this.clearRetry();
    // A stale signal waiting on its debounce is covered by this run.
    this.clearScheduled();
    const run = (async () => {
      let passTrigger = trigger;
      try {
        do {
          if (this.rerun) passTrigger = this.rerunTrigger ?? passTrigger;
          this.rerun = false;
          this.rerunTrigger = undefined;
          this.passNotices = undefined;
          try {
            const vouched = await this.applyChanges(passTrigger);
            this.failures = 0;
            const held = this.retryAt > Date.now();
            this.retryAt = 0;
            // A queued rerun covers a held signal.
            if (held && this.timerTrigger) {
              if (this.rerun) this.clearScheduled();
              else this.schedule(this.timerTrigger);
            }
            if (vouched !== undefined) {
              this.appliedNotices = Math.max(this.appliedNotices, vouched);
              this.onPassCompleted();
            }
          } catch (error) {
            // The owner rejected only this old snapshot. Preserve an already
            // requested fresh pass instead of waiting for another external poke.
            if (!(error instanceof StaleCacheAuthorityError) || !this.rerun)
              throw error;
          }
        } while (this.rerun && !this.disposed);
      } catch (error) {
        this.recordFailure();
        throw error;
      } finally {
        this.running = undefined;
        this.passNotices = undefined;
        this.retrying = false;
      }
    })();
    this.running = run;
    return run;
  }

  private schedule(trigger: CalendarDeltaTrigger): void {
    if (this.disposed) return;
    this.clearScheduled();
    this.timerTrigger = trigger;
    const wait = Math.max(this.debounceMs, this.retryAt - Date.now());
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.timerTrigger = undefined;
      this.run(trigger).catch((error) => {
        console.warn('Calendar delta sync failed', error);
      });
    }, wait);
  }

  private clearScheduled(): void {
    if (this.timer !== undefined) clearTimeout(this.timer);
    this.timer = undefined;
    this.timerTrigger = undefined;
  }

  private requestRerun(trigger: CalendarDeltaTrigger): void {
    this.rerun = true;
    this.rerunTrigger = trigger;
  }

  private armFallback(): void {
    if (this.disposed || !this.fallbackDue) return;
    if (this.fallbackTimer !== undefined) clearTimeout(this.fallbackTimer);
    this.fallbackTimer = setTimeout(() => {
      this.fallbackTimer = undefined;
      if (this.fallbackDue?.()) this.markStale('fallback');
      else this.armFallback();
    }, FALLBACK_DELTA_MS + this.fallbackOffset());
  }

  private notices(): number {
    return calendarDirectAnswers() + this.changeNotices;
  }

  private retryDue(): boolean {
    return this.failures <= MAX_DELTA_RETRIES && Date.now() >= this.retryAt;
  }

  private clearRetry(): void {
    if (this.retryTimer !== undefined) clearTimeout(this.retryTimer);
    this.retryTimer = undefined;
  }

  // A run can fail while the cache changes owner, which nothing else would
  // follow up on: retry it with backoff, a bounded number of times. The
  // backoff keeps growing past them, for the passes other signals ask for.
  private recordFailure(): void {
    this.failures += 1;
    this.clearRetry();
    if (this.disposed) return;
    const delay = Math.min(
      DELTA_RETRY_MAX_MS,
      DELTA_RETRY_BASE_MS * 2 ** (this.failures - 1)
    );
    this.retryAt = Date.now() + delay;
    // A signal that arrived during the failed pass waits for the backoff too.
    if (this.timerTrigger) this.schedule(this.timerTrigger);
    if (this.failures > MAX_DELTA_RETRIES) return;
    this.retryTimer = setTimeout(() => {
      this.retryTimer = undefined;
      fireAndForget(this.retry(), 'calendar-delta-retry');
    }, delay);
  }

  private async retry(): Promise<void> {
    if (!this.running) this.retrying = true;
    const run = await ResultAsync.fromPromise(this.run('retry'), (e) => e);
    if (run.isErr())
      console.warn('Calendar delta sync retry failed', run.error);
  }

  /**
   * Returns the direct answers and notices counted before this pass read the
   * server, or `undefined` when it stopped before the end of the change log.
   */
  private applyChanges(
    trigger: CalendarDeltaTrigger
  ): Promise<number | undefined> {
    this.armFallback();
    return Telemetry.span('calendar.delta_sync', async (span) => {
      span.setAttr('calendar.delta.trigger', trigger);
      const pass = await ResultAsync.fromPromise(
        this.applyChangesIn(span),
        (error) => error
      );
      if (pass.isErr()) {
        span.error(pass.error);
        throw pass.error;
      }
      return pass.value;
    });
  }

  private async applyChangesIn(span: DeltaSpan): Promise<number | undefined> {
    const generation = cacheSessionGeneration.capture();
    const state = await this.host.calendarRange(SYNC_STATE_RANGE);
    const notices = this.notices();
    this.passNotices = notices;
    if (state.kind === 'unsupported' || !state.watermark) return notices;
    span.setAttr('calendar.delta.links', state.watermark.length);
    if (state.watermark.length === 0) {
      // Rows cached while no inbox was visible: no change log reaches them,
      // and the server answers an empty `since` with its watermark alone.
      const current = await this.fetchChanges([]);
      span.setAttr('calendar.delta.pages', 1);
      const to = current.newWatermark.map(({ linkId, seq }) => ({
        linkId,
        seq,
      }));
      if (to.length > 0) await this.reset(to, generation, span, 'first_link');
      return notices;
    }
    let since = state.watermark;
    let calendarsChanged = false;
    let hasMore = false;
    let pages = 0;
    for (let page = 0; page < MAX_DELTA_PAGES && !this.disposed; page += 1) {
      const changes = await this.fetchChanges(since);
      pages += 1;
      span.setAttr('calendar.delta.pages', pages);
      const to = changes.newWatermark.map(({ linkId, seq }) => ({
        linkId,
        seq,
      }));
      if (changes.resetRequired) {
        const tracked = new Set(since.map((link) => link.linkId));
        const reason = to.some((link) => !tracked.has(link.linkId))
          ? 'new_link'
          : 'retention';
        await this.reset(to, generation, span, reason);
        return notices;
      }
      // A week the server answered, or one told of a change, rereads from the
      // cache on the commit, so only a pass with neither outstanding skips it.
      if (
        page === 0 &&
        notices <= this.appliedNotices &&
        state.freshness === 'fresh' &&
        changesNothing(changes, since, to)
      ) {
        span.setAttr('calendar.delta.unchanged', true);
        break;
      }
      const visible = new Set(to.map((link) => link.linkId));
      const removedLinkIds = since
        .map((link) => link.linkId)
        .filter((linkId) => !visible.has(linkId));
      await this.host.calendarCommit(
        {
          replacedEvents: changes.events.map((change) => ({
            eventKey: eventKey(change.event.id),
            occurrenceKeys: change.occurrences.map((occurrence) =>
              occurrenceKey(occurrence.id)
            ),
          })),
          deletedEventKeys: changes.deletedEventIds.map(eventKey),
          deletedCalendarKeys: changes.deletedCalendarIds.map(calendarKey),
          removedLinkIds,
          watermark: { kind: 'advance', since, to },
          ...(changes.hasMore ? {} : { freshness: 'fresh' as const }),
        },
        generation
      );
      calendarsChanged ||=
        changes.calendars.length > 0 ||
        changes.deletedCalendarIds.length > 0 ||
        removedLinkIds.length > 0;
      hasMore = changes.hasMore;
      if (!hasMore) break;
      since = to;
    }
    span.setAttr('calendar.delta.has_more', hasMore);
    if (calendarsChanged) await this.refetchCalendars();
    if (hasMore) this.markStale('continue');
    return hasMore || this.disposed ? undefined : notices;
  }

  /**
   * Drops every cached occurrence, event and covered span and starts over
   * from the server's watermark. Visible ranges observe the cleared coverage
   * and refetch.
   */
  private async reset(
    to: CalendarLinkWatermarkWire[],
    generation: string,
    span: DeltaSpan,
    reason: CalendarResetReason
  ): Promise<void> {
    span.setAttr('calendar.delta.reset', reason);
    await this.host.calendarCommit(
      { reset: true, watermark: { kind: 'merge', links: to } },
      generation
    );
    this.onReset();
    await this.refetchCalendars();
  }
}

let activeController: CalendarSyncController | undefined;

/** The controller of the mounted calendar cache, if any. */
export function activeCalendarSyncController():
  | CalendarSyncController
  | undefined {
  return activeController;
}

export function setActiveCalendarSyncController(
  controller: CalendarSyncController | undefined
): void {
  activeController = controller;
}

/**
 * Brings `host`'s cache forward for a read on it, through the controller
 * mounted for that host when the read asks. A read can start before the
 * controller of a host that just arrived is installed, or while the
 * retiring host's still is. Without `host`'s controller the cache is caught
 * up only while the server has answered no viewport directly on this page,
 * as a new controller would find it, and a read cannot bring it forward:
 * `behind`.
 */
export function calendarSyncSource(
  host: object
): Pick<CalendarSyncController, 'caughtUp' | 'willBeCaughtUp' | 'catchUp'> {
  const controller = () =>
    activeController?.syncs(host) ? activeController : undefined;
  return {
    caughtUp: () => controller()?.caughtUp() ?? calendarDirectAnswers() === 0,
    willBeCaughtUp: () =>
      controller()?.willBeCaughtUp() ?? calendarDirectAnswers() === 0,
    catchUp: async () => {
      const synced = controller();
      if (synced) return synced.catchUp();
      return calendarDirectAnswers() === 0 ? 'current' : 'behind';
    },
  };
}

import { cacheSessionGeneration } from '@graphql-cache/session-generation';
