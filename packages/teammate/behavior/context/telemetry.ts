/**
 * Telemetry: the agent's spans, through Macro's Telemetry facade, on a
 * tracer provider of the teammate's own. Exported only when the computer
 * gives an OTLP endpoint; the agent's process also keeps a summary of each
 * in its ring (`Base.ring`), endpoint or not. Spans record ids, counts and
 * outcomes, never content.
 */
import { createHash } from 'node:crypto';
import type {
  SpanRecord,
  SpanRing,
} from '@macro-inc/muppet/utilities/telemetry';
import {
  type Span,
  Telemetry,
  type TelemetryTracingProviderFactory,
} from '@macro-inc/observability/core';
import {
  context,
  trace as otelTrace,
  propagation,
  SpanStatusCode,
} from '@opentelemetry/api';
import { AsyncLocalStorageContextManager } from '@opentelemetry/context-async-hooks';
import {
  hrTimeToMilliseconds,
  W3CTraceContextPropagator,
} from '@opentelemetry/core';
import { OTLPTraceExporter } from '@opentelemetry/exporter-trace-otlp-http';
import type { Resource } from '@opentelemetry/resources';
import {
  BasicTracerProvider,
  BatchSpanProcessor,
  type ReadableSpan,
  type Sampler,
  type SpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import type { Trace, TraceSpan } from '../agent/trace.ts';
import { maskSecrets } from '../redaction/index.ts';
import { NotConfigured, startFlushLimitMs } from './startup.ts';

type Environment = Readonly<Record<string, string | undefined>>;

const serviceName = 'macro-agent';
const tracesPath = '/v1/traces';
/** Where a script's process finds the span it runs under. */
export const traceparentVariable = 'TRACEPARENT';

/** The OTLP traces URL the environment names, if any (standard OTel variables). */
export const tracesUrl = (environment: Environment): string | undefined => {
  const traces = environment.OTEL_EXPORTER_OTLP_TRACES_ENDPOINT;
  if (traces !== undefined && traces !== '') return traces;
  const base = environment.OTEL_EXPORTER_OTLP_ENDPOINT;
  if (base === undefined || base === '') return undefined;
  return `${base.replace(/\/+$/, '')}${tracesPath}`;
};

/**
 * The export's extra headers, from the standard `OTEL_EXPORTER_OTLP_HEADERS`
 * (`key=value,…`, values URL-encoded): the image names the computer there,
 * for a per-computer limit at the intake. A malformed entry is skipped.
 */
export const tracesHeaders = (
  environment: Environment
): Readonly<Record<string, string>> =>
  Object.fromEntries(
    (environment.OTEL_EXPORTER_OTLP_HEADERS ?? '')
      .split(',')
      .flatMap((entry) => {
        const [, key, value] =
          /^\s*([^=\s]+)\s*=\s*(.*?)\s*$/.exec(entry) ?? [];
        if (key === undefined || value === undefined || value === '') return [];
        try {
          return [[key.toLowerCase(), decodeURIComponent(value)]];
        } catch {
          return [];
        }
      })
  );

/**
 * What the agent runs on, as the image's launcher (`start-agent`) names it,
 * and the resource attribute every span of the agent's carries each in: the
 * image this boot runs (e.g. `macro-box-agent/2026-12-03f`), the runtime
 * (`image` for the image's own, else an update's `<version>:<digest>`), and
 * the agent repository's commit it runs. A span is tied to the code it ran
 * on by them; each is left out when unset (a Docker guest, an older image).
 */
const runsOn = [
  ['MACRO_COMPUTER_IMAGE', 'computer.image'],
  ['MACRO_AGENT_RUNTIME_ID', 'agent.runtime.id'],
  ['MACRO_AGENT_RUNTIME_REVISION', 'agent.runtime.revision'],
] as const;

/** The OTel settings a script's process exports with: where, what it runs on, and nothing secret. */
const telemetryVariables = [
  'OTEL_EXPORTER_OTLP_ENDPOINT',
  'OTEL_EXPORTER_OTLP_TRACES_ENDPOINT',
  'OTEL_DEPLOYMENT_ENVIRONMENT',
  ...runsOn.map(([variable]) => variable),
];

/** The one export header a script gets: the computer's name, never a credential. */
const computerHeader = 'x-macro-computer-id';
/** The resource attribute every span of the agent's carries the computer's id in: the harness's spans' name for it. */
const computerIdAttribute = 'computer_id';

/**
 * The telemetry settings to hand a child, as they are set here. Of the export
 * headers only the computer's passes, so an `Authorization` header set for a
 * self-hosted collector never reaches a script.
 */
export const telemetryEnvironment = (
  environment: Environment
): Readonly<Record<string, string>> => {
  const computer = tracesHeaders(environment)[computerHeader];
  return Object.fromEntries([
    ...telemetryVariables.flatMap((name) => {
      const value = environment[name];
      return value === undefined || value === '' ? [] : [[name, value]];
    }),
    ...(computer === undefined
      ? []
      : [
          [
            'OTEL_EXPORTER_OTLP_HEADERS',
            `${computerHeader}=${encodeURIComponent(computer)}`,
          ],
        ]),
  ]);
};

/** An opaque id for the agent's account, which is an email: never record it as is. */
export const agentTelemetryId = (agent: string): string =>
  createHash('sha256').update(agent).digest('hex').slice(0, 16);

/** Where `fail(category)` (the `Trace` port) puts the failure's class. */
export const errorClassAttribute = 'agent.error_class';
/** An exception's type, e.g. `TypeError`: letters only, never a message. */
const typeShape = /^[A-Za-z]{1,40}$/;

const statusOf = (span: ReadableSpan): SpanRecord['status'] => {
  if (span.status.code === SpanStatusCode.ERROR) return 'error';
  if (span.status.code === SpanStatusCode.OK) return 'ok';
  return 'unset';
};

/**
 * A failed span's class: the one `fail(category)` set, else the exception's
 * type (`TypeError`), else `error`. Never the status's message: `error(e)`
 * puts the error's own words there.
 */
const errorClassOf = (span: ReadableSpan): string => {
  const category = span.attributes[errorClassAttribute];
  if (typeof category === 'string') return category;
  const type = span.events
    .map((event) => event.attributes?.['exception.type'])
    .find((value) => typeof value === 'string');
  if (typeof type === 'string' && typeShape.test(type)) return type;
  return 'error';
};

/** An hrtime as an ISO instant. */
const isoOf = ([seconds, nanoseconds]: readonly [number, number]): string =>
  Temporal.Instant.fromEpochNanoseconds(
    BigInt(seconds) * 1_000_000_000n + BigInt(nanoseconds)
  ).toString();

/** The span as the ring keeps it: its scalar attributes, and a failure's class. */
export const spanRecord = (span: ReadableSpan): SpanRecord => {
  const { traceId, spanId } = span.spanContext();
  const parentSpanId = span.parentSpanContext?.spanId;
  const status = statusOf(span);
  return {
    traceId,
    spanId,
    ...(parentSpanId === undefined ? {} : { parentSpanId }),
    name: span.name,
    start: isoOf(span.startTime),
    durationMs: hrTimeToMilliseconds(span.duration),
    status,
    ...(status === 'error' ? { errorClass: errorClassOf(span) } : {}),
    attributes: Object.fromEntries(
      Object.entries(span.attributes).flatMap(([key, value]) =>
        typeof value === 'string' ||
        typeof value === 'number' ||
        typeof value === 'boolean'
          ? [[key, value]]
          : []
      )
    ),
  };
};

/** A ring that also tells its watchers of each span it keeps. */
export type WatchedRing = SpanRing & {
  /** Calls `listener` with each span recorded from now on; returns how to stop. */
  readonly watch: (listener: (span: SpanRecord) => void) => () => void;
  /** Says that copying a span or telling a watcher failed: logged, never thrown. */
  readonly failed: (error: unknown) => void;
};

/**
 * The ring, watched: e.g. failures are seen as their spans end. A watcher
 * that throws goes to `failed`, like a span that can't be copied: telemetry
 * never breaks the work, and never fails unseen.
 */
export const watchedRing = (
  ring: SpanRing,
  failed: (error: unknown) => void
): WatchedRing => {
  const listeners = new Set<(span: SpanRecord) => void>();
  return {
    record: (span) => {
      ring.record(span);
      for (const listener of listeners)
        try {
          listener(span);
        } catch (error) {
          failed(error);
        }
    },
    failed,
    recent: (filter) => ring.recent(filter),
    watch: (listener) => {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
};

/** Copies each finished span into the ring. Never throws: telemetry must not break a wake. */
export const ringProcessor = (ring: WatchedRing): SpanProcessor => ({
  onStart: () => undefined,
  onEnd: (span) => {
    // A span that can't be copied is still exported, and nothing here may
    // fail the work the span was around: it is logged instead.
    try {
      ring.record(spanRecord(span));
    } catch (error) {
      ring.failed(error);
    }
  },
  forceFlush: async () => undefined,
  shutdown: async () => undefined,
});

/**
 * The tracer provider of the agent's processes, installed as the OTel API's:
 * each finished span goes to the ring (when there is one) and, when the
 * computer names an endpoint, to OTLP, as far as `exported` lets it. Context
 * follows async calls, so spans parent across awaits; traceparents are W3C's,
 * so a script, a gateway or Macro continues the trace.
 */
export const installTracing = ({
  url,
  headers,
  ring,
  resource,
  sampler,
  exported,
}: {
  readonly url: string | undefined;
  readonly headers: Readonly<Record<string, string>>;
  readonly ring: WatchedRing | undefined;
  readonly resource?: Resource;
  readonly sampler: Sampler;
  /** The span as exported, or nothing when it isn't (the facade's sampling). */
  readonly exported: (span: ReadableSpan) => ReadableSpan | undefined;
}): BasicTracerProvider => {
  const exporting =
    url === undefined
      ? []
      : [
          new BatchSpanProcessor(
            new OTLPTraceExporter({ url, headers: { ...headers } })
          ),
        ];
  const provider = new BasicTracerProvider({
    ...(resource === undefined ? {} : { resource }),
    sampler,
    spanProcessors: [
      ...(ring === undefined ? [] : [ringProcessor(ring)]),
      ...exporting.map(
        (processor): SpanProcessor => ({
          onStart: (span, parent) => processor.onStart(span, parent),
          onEnd: (span) => {
            const out = exported(span);
            if (out) processor.onEnd(out);
          },
          forceFlush: () => processor.forceFlush(),
          shutdown: () => processor.shutdown(),
        })
      ),
    ],
  });
  // BasicTracerProvider has no register(): install it as the global API's,
  // which `Telemetry.span` resolves its tracer through.
  context.setGlobalContextManager(
    new AsyncLocalStorageContextManager().enable()
  );
  propagation.setGlobalPropagator(new W3CTraceContextPropagator());
  otelTrace.setGlobalTracerProvider(provider);
  return provider;
};

/** `installTracing` as the facade's provider. No user id is ever set: an agent's users' ids are emails. */
const agentTracingProvider =
  ({
    url,
    headers,
    ring,
  }: {
    readonly url: string | undefined;
    readonly headers: Readonly<Record<string, string>>;
    readonly ring: WatchedRing | undefined;
  }): TelemetryTracingProviderFactory =>
  (resource, _userId, sampling) => {
    const provider = installTracing({
      url,
      headers,
      ring,
      resource,
      sampler: sampling,
      exported: (span) => sampling.exported(span),
    });
    return {
      getTracer: (...args) => provider.getTracer(...args),
      forceFlush: () => provider.forceFlush(),
      shutdown: () => provider.shutdown(),
    };
  };

/** Starts the agent's telemetry, once per process, its spans kept in `ring` too. */
export const startTelemetry = ({
  environment,
  agent,
  ring,
}: {
  readonly environment: Environment;
  readonly agent: string;
  readonly ring?: WatchedRing;
}): Promise<void> =>
  startTelemetryAs({ environment, agentId: agentTelemetryId(agent), ring });

/** Starts telemetry for a helper process of the agent's, given its opaque id (`agentTelemetryId`). */
export const startTelemetryAs = async ({
  environment,
  agentId,
  ring,
}: {
  readonly environment: Environment;
  readonly agentId: string;
  /** Where this process keeps its own recent spans, if it does. */
  readonly ring?: WatchedRing;
}): Promise<void> => {
  const url = tracesUrl(environment);
  // The computer's id (a uuid, the one the harness knows it by), so a
  // computer's spans are found by it, in every process of the agent's.
  const computer = tracesHeaders(environment)[computerHeader];
  // No sampling: no class is configured, so every span this process makes
  // (the agent's: a wake, a reply run, a task, a script's run; a script's
  // own: its calls) is exported.
  await Telemetry.init({
    serviceName,
    environment: environment.OTEL_DEPLOYMENT_ENVIRONMENT ?? 'unset',
    tracesUrl: url,
    resourceAttributes: {
      'macro.agent.id': agentId,
      ...(computer === undefined ? {} : { [computerIdAttribute]: computer }),
      ...Object.fromEntries(
        runsOn.flatMap(([variable, attribute]) => {
          const value = environment[variable];
          return value === undefined || value === ''
            ? []
            : [[attribute, value]];
        })
      ),
    },
    // Spans are made either way: the ring keeps them when nothing exports.
    enabled: async () => url !== undefined || ring !== undefined,
    tracingProvider: agentTracingProvider({
      url,
      headers: tracesHeaders(environment),
      ring,
    }),
  });
  // A span hands on its trace context only once enablement settles: a wake
  // that started before then would send no traceparent to its model calls.
  await Telemetry.flush();
};

/** The agent id a start that failed before it knew the agent is recorded under: the export's headers still name the computer. */
export const unconfiguredAgentId = 'unconfigured';

/** The span a start that can't begin exports, and what it records. */
export const failedStart = {
  span: 'agent.start.failed',
  failure: 'agent.start.failure',
  message: 'error.message',
} as const;

/**
 * Reports a start that its configuration stops before telemetry would begin:
 * one `agent.start.failed` span, under the computer's setup trace when the
 * image passes one, exported to the endpoint the agent would use. A start
 * that fails this early exports nothing else, so without this nobody sees
 * why without a shell on the computer. `message` names variables, files and
 * keys (a model setting aside), never a secret, and is masked besides. Never
 * throws, and waits at most
 * {@link startFlushLimitMs}: an unreachable collector must not hold up the
 * exit.
 */
export const reportFailedStart = async ({
  environment,
  agentId,
  message,
  wait,
}: {
  readonly environment: Environment;
  readonly agentId: string;
  readonly message: string;
  readonly wait: (ms: number) => Promise<void>;
}): Promise<void> => {
  const masked = maskSecrets(message).value;
  const record = () =>
    Telemetry.span(failedStart.span, async (span) => {
      span.setAttr(failedStart.failure, 'configuration');
      span.setAttr(failedStart.message, masked);
      span.error(new NotConfigured(masked));
    });
  const report = async () => {
    await startTelemetryAs({ environment, agentId });
    const traceparent = environment[setupTraceparentVariable];
    await (traceparent === undefined || traceparent === ''
      ? record()
      : Telemetry.remoteContext(traceparent).run(record));
    await Telemetry.flush();
  };
  // Reporting never changes how the start ends: a failure here (e.g. an
  // endpoint that isn't a URL) is said on stderr, and the exit stays 78.
  await Promise.race([
    report().catch((error: unknown) => {
      console.error(
        `can't report the failed start: ${error instanceof Error ? error.message : String(error)}`
      );
    }),
    wait(startFlushLimitMs),
  ]);
};

/** How many secrets were masked out of a span's own attributes; never which. */
export const maskedAttributesAttribute = 'telemetry.secrets_masked';

type SetAttribute = TraceSpan['set'];

/**
 * One span's `set`, with a text value masked (`redaction`) before it is set,
 * and the span's count of masked secrets beside it: spans carry ids and
 * counts, but one that picks up a token by mistake doesn't export it.
 */
export const maskingSet = (set: SetAttribute): SetAttribute => {
  let masked = 0;
  return (key, value) => {
    if (typeof value !== 'string') return set(key, value);
    const clean = maskSecrets(value);
    set(key, clean.value);
    if (clean.count === 0) return;
    masked += clean.count;
    set(maskedAttributesAttribute, masked);
  };
};

/** The agent's `Trace` port over the facade, its attributes masked (`maskingSet`). */
export const trace: Trace = (name, run, parent) => {
  const start = () =>
    Telemetry.span(name, (span) =>
      run({
        set: maskingSet((key, value) => span.setAttr(key, value)),
        traceparent: () => span.traceparent(),
        fail: (category) => {
          span.setAttr(errorClassAttribute, category);
          span.error(new Error(category));
        },
      })
    );
  return parent === undefined || parent === ''
    ? start()
    : Telemetry.remoteContext(parent).run(start);
};

/** Where the image puts the computer's setup trace, so the agent's start joins it. */
export const setupTraceparentVariable = 'MACRO_SETUP_TRACEPARENT';

/** Where the image's launcher (`start-agent`) passes the times of its steps. */
export const launchTimingsVariable = 'MACRO_LAUNCH_TIMINGS';

/** The launcher's run, in Unix milliseconds: from its start to its exec of the runtime. */
export type LaunchTimings = {
  readonly started: number;
  readonly steps: readonly {
    readonly name: string;
    readonly start: number;
    readonly end: number;
  }[];
  readonly ended: number;
};

const microseconds = (digits: string): number => Number(digits) / 1000;

/**
 * Reads the launcher's timings, `started:<µs>,<step>:<µs>:<µs>,…,exec:<µs>`
 * (Unix microseconds, bash's EPOCHREALTIME). Anything else is ignored: the
 * start is then timed from the process alone.
 */
export const launchTimings = (
  raw: string | undefined
): LaunchTimings | undefined => {
  const items = (raw ?? '').split(',');
  const first = /^started:(\d+)$/.exec(items[0] ?? '');
  const last = /^exec:(\d+)$/.exec(items.at(-1) ?? '');
  if (first?.[1] === undefined || last?.[1] === undefined || items.length < 2)
    return undefined;
  const steps = items.slice(1, -1).map((item) => {
    const [, name, start, end] = /^([a-z_]+):(\d+):(\d+)$/.exec(item) ?? [];
    return name === undefined || start === undefined || end === undefined
      ? undefined
      : { name, start: microseconds(start), end: microseconds(end) };
  });
  if (steps.some((step) => step === undefined)) return undefined;
  return {
    started: microseconds(first[1]),
    steps: steps.filter((step) => step !== undefined),
    ended: microseconds(last[1]),
  };
};

/** The launcher's run as `agent.launch`, a child of the active span, with a child per step. */
const recordLaunch = ({ started, steps, ended }: LaunchTimings): void => {
  const launch = Telemetry.span('agent.launch', { startTime: started });
  launch.run(() => {
    for (const { name, start, end } of steps)
      Telemetry.span(`agent.launch.${name}`, { startTime: start }).end(end);
  });
  launch.end(ended);
};

/** Times one step of the agent's start as a child span of it. */
export type StartPhase = <Value>(
  name: string,
  run: (span: Span) => Promise<Value>
) => Promise<Value>;

/** Runs `run`, marking `span` failed when it throws, so a failed start exports as one. */
const failing = async <Value>(
  span: Span,
  run: () => Promise<Value>
): Promise<Value> => {
  try {
    return await run();
  } catch (error) {
    span.error(error);
    throw error;
  }
};

/** A step of the start that ran before its span could: from `start` (the process's start when absent) to `end`, Unix ms. */
export type EarlierStep = {
  readonly name: string;
  readonly start?: number;
  readonly end: number;
};

/**
 * Runs the agent's start as one `agent.start` span, from the launcher's start
 * when it passes its timings (its steps become `agent.launch.*`), otherwise
 * from the process's own start (so loading the code counts), under the
 * computer's setup trace when the image passes one. Work begun inside, such as the greeting, joins it;
 * the event loop must start outside (a context captured before this), so
 * each wake stays a trace of its own.
 */
export const traceStart = <Value>(
  environment: Environment,
  run: (phase: StartPhase) => Promise<Value>,
  earlier: readonly EarlierStep[] = [],
  /** Set on the start's span, masked (`maskSecrets`). */
  attributes: Readonly<Record<string, string>> = {}
): Promise<Value> => {
  const processStart = Date.now() - process.uptime() * 1000;
  const launch = launchTimings(environment[launchTimingsVariable]);
  const start = () =>
    Telemetry.span(
      'agent.start',
      { startTime: launch?.started ?? processStart },
      (span) => {
        for (const [key, value] of Object.entries(attributes))
          span.setAttr(key, maskSecrets(value).value);
        // The launcher's steps, then those in this process that ran before
        // telemetry could record them, backdated.
        if (launch !== undefined) recordLaunch(launch);
        for (const step of earlier)
          Telemetry.span(step.name, {
            startTime: step.start ?? processStart,
          }).end(step.end);
        return failing(span, () =>
          run((name, step) =>
            span.span(name, (child) => failing(child, () => step(child)))
          )
        );
      }
    );
  const traceparent = environment[setupTraceparentVariable];
  return traceparent === undefined || traceparent === ''
    ? start()
    : Telemetry.remoteContext(traceparent).run(start);
};

/** The longest a command's process waits for its spans' export before it exits: less than `stopGraceMs` (`shell.ts`). */
export const exitFlushLimitMs = 3_000;

/** Runs `run` under the span a parent process passed in TRACEPARENT, if any. */
export const underParent = <Value>(
  environment: Environment,
  run: () => Promise<Value>
): Promise<Value> => {
  const traceparent = environment[traceparentVariable];
  return traceparent === undefined || traceparent === ''
    ? run()
    : Telemetry.remoteContext(traceparent).run(run);
};
