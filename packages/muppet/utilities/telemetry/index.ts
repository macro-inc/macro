/**
 * The agent's own recent spans, kept in memory so it can read them: what
 * ran, how long it took, what failed. A span exporter elsewhere sends spans
 * on; this keeps a summary of each for the last half hour: ids, timings,
 * the outcome, the error's class (never its message) and the span's
 * id-like attributes. Text is left out: a string with any whitespace in it,
 * or a long one, is content (a title, a message, a page's words), not an id,
 * so the agent never reads back words that came from outside.
 *
 *     const spans = spanRing({ clock });
 *     behavior().decorate({ spans }).capability(telemetry)
 */
import { z } from 'zod';
import { module } from '../../core/capability.ts';
import { type Clock, instant, milliseconds } from '../time/index.ts';

/** One finished span, as the agent may read it. No content: ids, counts, outcomes. */
export type SpanRecord = {
  readonly traceId: string;
  readonly spanId: string;
  readonly parentSpanId?: string;
  readonly name: string;
  /** When it started, ISO 8601. */
  readonly start: string;
  readonly durationMs: number;
  readonly status: 'ok' | 'error' | 'unset';
  /** The error's class, e.g. `threw`, never its message. */
  readonly errorClass?: string;
  readonly attributes: Readonly<Record<string, string | number | boolean>>;
};

/** Which spans to read. Every field narrows; none means all. */
export type Filter = {
  readonly traceId?: string;
  /** A name prefix: `agent.capability_script` matches `.check` too. */
  readonly name?: string;
  /** `error` for the failed ones; `ok` for the rest (a span that didn't fail is ok, whether or not it said so). */
  readonly status?: 'ok' | 'error';
  /** Only spans that started at or after this: an ISO time, or a length of time back from now (`10m`, `PT10M`). */
  readonly since?: string;
  /** At most this many, newest last. Default 200, at most 1,000. */
  readonly limit?: number;
};

/** A span record as another process sends it (a script's, or the ring's over a relay). */
export const SpanRecordSchema: z.ZodType<SpanRecord> = z.object({
  traceId: z.string(),
  spanId: z.string(),
  parentSpanId: z.string().optional(),
  name: z.string(),
  start: z.string(),
  durationMs: z.number(),
  status: z.enum(['ok', 'error', 'unset']),
  errorClass: z.string().optional(),
  attributes: z.record(
    z.string(),
    z.union([z.string(), z.number(), z.boolean()])
  ),
});

/** A filter as another process sends it. */
export const FilterSchema: z.ZodType<Filter> = z.object({
  traceId: z.string().optional(),
  name: z.string().optional(),
  status: z.enum(['ok', 'error']).optional(),
  since: z.string().optional(),
  limit: z.number().int().optional(),
});

export type SpanRing = {
  /** Keeps a span, once it has finished. */
  readonly record: (span: SpanRecord) => void;
  /** The kept spans that pass the filter, oldest first. */
  readonly recent: (filter?: Filter) => readonly SpanRecord[];
};

/** How many spans a read returns when it doesn't say. */
export const defaultLimit = 200;
/** The most a read returns, whatever it asks for. */
export const mostLimit = 1_000;
/** Longer values are content, not ids: they are left out. */
export const longestValue = 256;

/** An id, a class, a name or a count: one short token, no whitespace. */
const idLike = /^\S{1,256}$/u;
/** A span with more attributes than this keeps the first ones only. */
export const mostAttributes = 64;

/** The attributes a summary may keep: numbers, booleans and id-like strings. */
const kept = (attributes: SpanRecord['attributes']): SpanRecord['attributes'] =>
  Object.fromEntries(
    Object.entries(attributes)
      .filter(([, value]) => typeof value !== 'string' || idLike.test(value))
      .slice(0, mostAttributes)
  );

/** Spans that started at or after this instant. */
const sinceInstant = (
  since: string,
  now: Temporal.Instant
): Temporal.Instant => {
  // A date is an instant, and its error says what was wrong with it.
  if (/^\d{4}-/.test(since.trim())) return instant(since);
  return now.subtract({ milliseconds: milliseconds(since) });
};

/** When a span started; one whose start doesn't parse counts as started when it was recorded. */
const startOf = (span: SpanRecord, recorded: Temporal.Instant) => {
  try {
    return instant(span.start);
  } catch {
    return recorded;
  }
};

/**
 * The spans of the last `window`, and at most `cap` of them: the oldest go
 * first. A span's age counts from when it was recorded, which is when it
 * ended.
 */
export const spanRing = ({
  clock,
  window = Temporal.Duration.from({ minutes: 30 }),
  cap = 20_000,
}: {
  readonly clock: Pick<Clock, 'now'>;
  readonly window?: Temporal.Duration;
  readonly cap?: number;
}): SpanRing => {
  /** Each span with when it was recorded and when it started. */
  let entries: {
    readonly at: Temporal.Instant;
    readonly started: Temporal.Instant;
    readonly span: SpanRecord;
  }[] = [];
  // Dropped from the front lazily: an index, so a full ring doesn't shift
  // 20,000 entries for each new one.
  let first = 0;
  const evict = (now: Temporal.Instant) => {
    const oldest = now.subtract(window);
    while (
      first < entries.length &&
      (entries.length - first > cap ||
        Temporal.Instant.compare(entries[first]?.at ?? now, oldest) < 0)
    )
      first += 1;
    if (first > cap) {
      entries = entries.slice(first);
      first = 0;
    }
  };
  return {
    record: (span) => {
      const now = clock.now();
      entries.push({
        at: now,
        started: startOf(span, now),
        span: { ...span, attributes: kept(span.attributes) },
      });
      evict(now);
    },
    recent: (filter = {}) => {
      const now = clock.now();
      evict(now);
      const since =
        filter.since === undefined
          ? undefined
          : sinceInstant(filter.since, now);
      const limit = Math.max(
        0,
        Math.min(filter.limit ?? defaultLimit, mostLimit)
      );
      const matching = entries
        .slice(first)
        .filter(
          ({ span, started }) =>
            (filter.traceId === undefined || span.traceId === filter.traceId) &&
            (filter.name === undefined || span.name.startsWith(filter.name)) &&
            (filter.status === undefined ||
              (span.status === 'error') === (filter.status === 'error')) &&
            (since === undefined ||
              Temporal.Instant.compare(started, since) >= 0)
        )
        .map(({ span }) => span);
      return limit === 0 ? [] : matching.slice(-limit);
    },
  };
};

/**
 * What the capability reads spans through: a ring in the process that keeps
 * them, or a client of that process's ring in another (a script's).
 */
export type SpanReader = {
  readonly recent: (
    filter?: Filter
  ) => readonly SpanRecord[] | Promise<readonly SpanRecord[]>;
};

type Context = { readonly spans: SpanReader };

/**
 * Your own recent spans (the ring's window: 30 minutes), oldest first: what your agent's
 * process ran (wakes, scripts as it ran them, its Macro calls). Ids, timings
 * and outcomes only, never content. Model calls are not here: the gateway
 * traces them.
 */
export const recent = async (
  context: Context,
  filter: Filter = {}
): Promise<readonly SpanRecord[]> => await context.spans.recent(filter);

export const telemetry = module({
  name: 'telemetry',
  summary:
    'Read your own recent spans: what ran, how long it took, what failed.',
  docs: 'Use it to see why something failed or was slow before you try again. Filter by traceId, a name prefix, status or since.',
  file: import.meta.path,
  functions: { recent },
});
