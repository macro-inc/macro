import {
  firstRequestIn,
  TRACE_PARENT_CONTEXT_KEY,
} from '@app/lib/urql-solid/trace-parent-exchange';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  isGraphqlServerFault,
  isTransientRequestError,
} from '@core/util/request-error';
import type { QueryRevalidation } from '@graphql-cache/exchange/optimistic';
import {
  type Span,
  Telemetry,
  type TraceContext,
} from '@macro-inc/observability';
import type { GraphqlNotificationPatch } from '@service-storage/graphql-soup-websocket';
import { type Client, createRequest } from '@urql/core';

type QueryClient = Pick<Client, 'query'>;
export type ChannelNotificationReader = {
  enabled: boolean;
  fetching: boolean;
  /** A heterogeneous unread indicator also needs non-channel edge membership. */
  scope?: 'all-entities';
  /** Omitted for channel lists, which can gain previously absent channels. */
  channelId?: string;
  /** Explicit member set for by-ID channel lookups; unrelated channels are ignored. */
  channelIds?: ReadonlySet<string>;
  /** The channel types a channel list shows, so it can wait for a new one. */
  channelTypes?: readonly string[];
  filtered: boolean;
  notificationIds: readonly string[];
};
/** A new channel a list's first page has yet to show. */
type AwaitedChannel = { until: number; reads: number };
type Waiter = {
  generation: number;
  resolve: () => void;
  reject: (error: unknown) => void;
  /** Waits its turn as live updates do, not as an explicit refresh. */
  background?: boolean;
  /**
   * A read again's: when it was asked for, since when its page missed updates,
   * and how many attempts it has waited on.
   */
  readAgain?: { queuedAt: number; missedSince: number; attempts: number };
};
/** How one attempt for a read again ended, for its span. */
type ReadAgainOutcome = 'landed' | 'retrying' | 'failed' | 'dropped';
type Job = {
  query: QueryRevalidation;
  readers: Set<ChannelNotificationReader>;
  generation: number;
  completed: number;
  running: boolean;
  retryAt: number;
  failures: number;
  blocked: boolean;
  waiters: Waiter[];
  awaited: Map<string, AwaitedChannel>;
  trace?: TraceContext;
};

/**
 * How long a list keeps reading its first page for a new channel. List pages
 * come from a read replica, which can lag the write by tens of seconds.
 */
const NEW_CHANNEL_WAIT_MS = 60_000;
const NEW_CHANNEL_MAX_READ_DELAY_MS = 16_000;

const coordinators = new WeakMap<QueryClient, ChannelNotificationRefresh>();

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

/**
 * The span for one attempt at a job a read again waits on: how long that read
 * has waited in the queue, how long its page has missed updates, and which of
 * its attempts this is (the job's failures before it was asked for are not
 * its own). Undefined for a job no read again waits on. A recovery's
 * `trace` that queued the job keeps the span in that trace.
 */
function startReadAgainAttempt(
  job: Job,
  trace: TraceContext | undefined
): Span | undefined {
  const readAgain = job.waiters.find((waiter) => waiter.readAgain)?.readAgain;
  if (!readAgain) return undefined;
  readAgain.attempts += 1;
  const now = Date.now();
  const start = () => Telemetry.span('channel_list.read_again');
  const span = trace ? trace.run(start) : start();
  span.setAttr('channel_list.queued_ms', now - readAgain.queuedAt);
  span.setAttr('channel_list.missed_ms', now - readAgain.missedSince);
  span.setAttr('channel_list.read_attempt', readAgain.attempts);
  return span;
}

/** Continuation pages cannot show a new channel; only the first page waits. */
function isFirstSoupPage(query: QueryRevalidation): boolean {
  const variables: unknown = query.variables;
  return (
    isRecord(variables) &&
    isRecord(variables.input) &&
    variables.input.initial != null
  );
}

function soupItemIds(data: unknown): Set<string> {
  const soup =
    isRecord(data) && isRecord(data.user) ? data.user.soup : undefined;
  const items = isRecord(soup) ? soup.items : undefined;
  if (!Array.isArray(items)) return new Set();
  return new Set(
    items.flatMap((item) =>
      isRecord(item) && typeof item.id === 'string' ? [item.id] : []
    )
  );
}

/** One queue per client; no global notification feed is mounted or inspected. */
export function channelNotificationRefresh(client: QueryClient) {
  let coordinator = coordinators.get(client);
  if (!coordinator) {
    coordinator = new ChannelNotificationRefresh(client);
    coordinators.set(client, coordinator);
  }
  return coordinator;
}

export function disposeChannelNotificationRefresh(client: QueryClient) {
  coordinators.get(client)?.dispose();
  coordinators.delete(client);
}

/** Durable replay falls back to the exchange when no matching reader exists. */
export function delegateChannelNotificationRefresh(
  client: QueryClient,
  query: QueryRevalidation,
  trace?: TraceContext
): boolean {
  return coordinators.get(client)?.invalidateQuery(query, trace) ?? false;
}

export class ChannelNotificationRefresh {
  private jobs = new Map<number, Job>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private timerAt = 0;
  private active = 0;
  private disposed = false;
  private listening = false;
  private epoch = 0;
  private suspended = false;

  constructor(private readonly client: QueryClient) {}

  register(query: QueryRevalidation, reader: ChannelNotificationReader) {
    const key = createRequest(query.document, query.variables).key;
    let job = this.jobs.get(key);
    if (!job) {
      job = {
        query,
        readers: new Set(),
        generation: 0,
        completed: 0,
        running: false,
        retryAt: 0,
        failures: 0,
        blocked: false,
        waiters: [],
        awaited: new Map(),
      };
      this.jobs.set(key, job);
    }
    job.readers.add(reader);
    this.listen();
    return () => {
      if (!job.readers.delete(reader)) return;
      if (job.readers.size) return;
      if (!job.running) this.jobs.delete(key);
      job.completed = job.generation;
      this.settle(
        job,
        Infinity,
        new Error('Channel notification reader closed')
      );
      if (![...this.jobs.values()].some((job) => job.readers.size))
        this.stopListening();
    };
  }

  /** Called when reactive enabled/loading state changes; does not invalidate. */
  changed = () => {
    for (const job of this.jobs.values()) {
      if (!this.enabled(job))
        this.settle(
          job,
          Infinity,
          new Error('Channel notification reader disabled')
        );
    }
    this.schedule();
  };

  invalidateQuery(query: QueryRevalidation, trace?: TraceContext): boolean {
    const job = this.jobs.get(
      createRequest(query.document, query.variables).key
    );
    // Decline work we cannot run so committed writes retain their network fallback.
    if (!job || !this.enabled(job) || job.blocked) return false;
    job.trace ??= trace;
    this.invalidate(job);
    this.schedule();
    return true;
  }

  /**
   * Reads a registered query again as a live update would, in its turn and
   * under its backoff, and answers whether that read landed. It waits through
   * the retries of a failure that can recover, and answers false when the
   * query cannot run, fails for good, or its readers close first. Each
   * attempt is its own `channel_list.read_again` span, which records how long
   * the read waited and how long its page has missed updates (since
   * `missedSince`).
   */
  readAgain(query: QueryRevalidation, missedSince: number): Promise<boolean> {
    const job = this.jobs.get(
      createRequest(query.document, query.variables).key
    );
    if (!job || !this.enabled(job) || job.blocked)
      return Promise.resolve(false);
    this.invalidate(job);
    const landed = new Promise<boolean>((resolve) => {
      job.waiters.push({
        generation: job.generation,
        resolve: () => resolve(true),
        reject: () => resolve(false),
        background: true,
        readAgain: { queuedAt: Date.now(), missedSince, attempts: 0 },
      });
    });
    this.schedule();
    return landed;
  }

  /** Explicit refreshes await one attempt. Background recovery never fails a mutation. */
  async refresh(queries: readonly QueryRevalidation[]): Promise<void> {
    const jobs = new Set(
      queries
        .map((query) =>
          this.jobs.get(createRequest(query.document, query.variables).key)
        )
        .filter((job): job is Job => !!job && this.enabled(job))
    );
    const promises = [...jobs].map((job) => {
      this.invalidate(job);
      job.blocked = false;
      job.retryAt = 0;
      return new Promise<void>((resolve, reject) => {
        job.waiters.push({ generation: job.generation, resolve, reject });
      });
    });
    this.schedule();
    await Promise.all(promises);
  }

  /**
   * A push brought a channel the viewer was just added to, read from the
   * primary. Lists that show its type read their first page again until it is
   * there, since the page may come from a replica that has not seen it yet.
   */
  expectChannel(
    channel: { id: string; channelType: string },
    shouldRefresh?: (query: QueryRevalidation) => boolean
  ) {
    const until = Date.now() + NEW_CHANNEL_WAIT_MS;
    for (const job of this.jobs.values()) {
      // Each message in a new conversation pushes it again; keep the first wait.
      if (job.awaited.has(channel.id) || !isFirstSoupPage(job.query)) continue;
      const shows = [...job.readers].some(
        (reader) =>
          reader.enabled && reader.channelTypes?.includes(channel.channelType)
      );
      if (!shows || (shouldRefresh && !shouldRefresh(job.query))) continue;
      job.awaited.set(channel.id, { until, reads: 0 });
      this.invalidate(job);
    }
    this.schedule();
  }

  suspend(suspended: boolean) {
    this.suspended = suspended;
    if (!suspended) this.reconnect();
  }

  /** Fence work from a replaced cache/session while retaining mounted readers. */
  reset() {
    this.epoch += 1;
    for (const job of this.jobs.values()) {
      this.settle(
        job,
        Infinity,
        new Error('Channel notification cache replaced')
      );
      job.failures = 0;
      job.retryAt = 0;
      job.blocked = false;
      job.awaited.clear();
      job.trace = undefined;
    }
    this.reconnect();
  }

  reconnect() {
    for (const job of this.jobs.values()) {
      if (this.enabled(job)) this.invalidate(job);
    }
    this.schedule();
  }

  onPatch(patch: GraphqlNotificationPatch, normalized: boolean) {
    if (patch.__typename === 'GraphqlCacheDeletion') {
      if (patch.graphqlTypeName === 'GraphqlNotification') {
        const owners = [...this.jobs.values()].filter((job) =>
          [...job.readers].some((reader) =>
            reader.notificationIds.includes(patch.entityId)
          )
        );
        // A deletion contains no parent channel. Heterogeneous witnesses may
        // depend on a deleted *seen* thread reason they never selected, so they
        // must recover even when another reader owns the deleted notification.
        const affected = owners.length
          ? new Set([
              ...owners,
              ...[...this.jobs.values()].filter((job) =>
                [...job.readers].some(
                  (reader) => reader.scope === 'all-entities'
                )
              ),
            ])
          : this.jobs.values();
        for (const job of affected) {
          if (this.enabled(job)) this.invalidate(job);
        }
      } else if (patch.graphqlTypeName === 'GraphqlSoupChannel') {
        this.invalidateChannel(patch.entityId);
      } else return;
    } else {
      if (patch.notification.entityType === 'CHANNEL') {
        this.invalidateChannel(
          patch.notification.entityId,
          normalized && patch.__typename === 'GraphqlUpdatedNotification'
            ? patch.notification.id
            : undefined
        );
      } else {
        // A changed normalized state can remove the only bounded witness; a
        // new notification can add an entity absent from the current page.
        for (const job of this.jobs.values()) {
          if (
            [...job.readers].some(
              (reader) => reader.enabled && reader.scope === 'all-entities'
            )
          )
            this.invalidate(job);
        }
      }
    }
    this.schedule();
  }

  dispose() {
    this.disposed = true;
    this.stopListening();
    for (const job of this.jobs.values()) {
      this.settle(
        job,
        Infinity,
        new Error('Channel notification client closed')
      );
    }
    this.jobs.clear();
  }

  private enabled(job: Job) {
    return [...job.readers].some((reader) => reader.enabled);
  }

  private invalidate(job: Job) {
    job.generation += 1;
  }

  private invalidateChannel(channelId: string, normalizedUpdateId?: string) {
    for (const job of this.jobs.values()) {
      if (
        [...job.readers].some(
          (reader) =>
            reader.enabled &&
            (!reader.channelId || reader.channelId === channelId) &&
            (!reader.channelIds || reader.channelIds.has(channelId)) &&
            // Updating a normalized record cannot add it to an older edge.
            (normalizedUpdateId === undefined ||
              reader.filtered ||
              !reader.notificationIds.includes(normalizedUpdateId))
        )
      )
        this.invalidate(job);
    }
  }

  private available(job: Job) {
    return (
      !this.disposed &&
      !this.suspended &&
      this.enabled(job) &&
      !job.running &&
      !job.blocked &&
      job.generation > job.completed &&
      ![...job.readers].some((reader) => reader.enabled && reader.fetching) &&
      // Explicit user refreshes may run in hidden tabs. Background work waits.
      (this.awaitedExplicitly(job) ||
        (!document.hidden && navigator.onLine !== false))
    );
  }

  private schedule = () => {
    if (this.disposed || this.active >= 4) return;
    const ready = [...this.jobs.values()].filter((job) => this.available(job));
    if (!ready.length) return;
    const delay = Math.max(
      100,
      Math.min(...ready.map((job) => job.retryAt)) - Date.now()
    );
    const deadline = Date.now() + delay;
    if (this.timer !== undefined && this.timerAt <= deadline) return;
    clearTimeout(this.timer);
    this.timerAt = deadline;
    this.timer = setTimeout(this.flush, delay);
  };

  private flush = () => {
    this.timer = undefined;
    for (const [key, job] of [...this.jobs]) {
      if (this.active >= 4) break;
      if (!this.available(job) || job.retryAt > Date.now()) continue;
      // Rotate dispatched operations so a busy channel cannot starve others.
      this.jobs.delete(key);
      this.jobs.set(key, job);
      fireAndForget(this.run(key, job), 'channel-notification-refresh');
    }
    this.schedule();
  };

  private async run(key: number, job: Job) {
    const generation = job.generation;
    const epoch = this.epoch;
    const trace = job.trace;
    job.trace = undefined;
    job.running = true;
    this.active += 1;
    // A live update's read belongs to no flow; each attempt for a read again
    // is its own span, opened as it sends, so a read that waits on a hidden
    // or offline tab holds no span open.
    const attempt = startReadAgainAttempt(job, trace);
    const parent = attempt ?? trace;
    let outcome: ReadAgainOutcome = 'dropped';
    try {
      const result = await this.client
        .query(job.query.document, job.query.variables, {
          requestPolicy: 'network-only',
          ...(parent
            ? { [TRACE_PARENT_CONTEXT_KEY]: firstRequestIn(parent) }
            : {}),
        })
        .toPromise();
      if (this.disposed || epoch !== this.epoch || !job.readers.size) return;
      if (result.error) throw result.error;
      outcome = 'landed';
      job.completed = generation;
      job.failures = 0;
      job.retryAt = 0;
      this.settle(job, generation);
      if (job.awaited.size) this.readAgainForMissingChannels(job, result.data);
    } catch (error) {
      if (this.disposed || epoch !== this.epoch || !job.readers.size) return;
      job.failures += 1;
      // A resolver fault answers 200 with uncoded GraphQL errors; it clears
      // when the server recovers, so it backs off like a transport failure.
      if (
        error instanceof Error &&
        (isTransientRequestError(error) || isGraphqlServerFault(error))
      ) {
        outcome = 'retrying';
        job.trace ??= trace;
        // Reads again wait for the retry; explicit refreshes report the failure.
        this.settle(job, generation, error, true);
        job.retryAt =
          Date.now() +
          Math.min(30_000, 1000 * 2 ** Math.min(job.failures - 1, 5));
      } else {
        outcome = 'failed';
        job.blocked = true;
        // Later generations cannot run while blocked; reject their callers too.
        this.settle(job, Infinity, error);
      }
      // A fixed message: an error's own text can carry the request's URL. The
      // outcome says whether it retries.
      attempt?.error('Channel list read again failed');
      console.warn('Failed to refresh channel notifications', error);
    } finally {
      attempt?.setAttr('channel_list.read_outcome', outcome);
      attempt?.end();
      job.running = false;
      this.active -= 1;
      if (!job.readers.size) this.jobs.delete(key);
      this.schedule();
    }
  }

  private readAgainForMissingChannels(job: Job, data: unknown) {
    const shown = soupItemIds(data);
    const now = Date.now();
    let nextRead: number | undefined;
    for (const [id, awaited] of job.awaited) {
      if (shown.has(id) || now >= awaited.until) {
        job.awaited.delete(id);
        continue;
      }
      awaited.reads += 1;
      const delay = Math.min(
        NEW_CHANNEL_MAX_READ_DELAY_MS,
        1000 * 2 ** (awaited.reads - 1)
      );
      nextRead = Math.min(nextRead ?? Infinity, now + delay);
    }
    if (nextRead === undefined) return;
    this.invalidate(job);
    // An explicit refresh waiting on this job reads at once, not after the backoff.
    if (!this.awaitedExplicitly(job)) job.retryAt = nextRead;
  }

  private awaitedExplicitly(job: Job) {
    return job.waiters.some((waiter) => !waiter.background);
  }

  private settle(
    job: Job,
    generation: number,
    error?: unknown,
    retrying = false
  ) {
    const settles = (waiter: Waiter) =>
      waiter.generation <= generation && !(retrying && waiter.background);
    const settled = job.waiters.filter(settles);
    job.waiters = job.waiters.filter((waiter) => !settles(waiter));
    for (const waiter of settled) {
      if (error !== undefined) waiter.reject(error);
      else waiter.resolve();
    }
  }

  private listen() {
    if (this.listening || this.disposed) return;
    this.listening = true;
    document.addEventListener('visibilitychange', this.changed);
    window.addEventListener('online', this.changed);
  }

  private stopListening() {
    clearTimeout(this.timer);
    this.timer = undefined;
    this.listening = false;
    document.removeEventListener('visibilitychange', this.changed);
    window.removeEventListener('online', this.changed);
  }
}
