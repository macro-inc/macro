import {
  createWorkerTraceConfig,
  instrument,
  instrumentDO,
} from '@macro-inc/observability/worker';
import type { ExecutionContext } from 'hono';
import { createAlertChannel } from './channel';
import { parseAlertBundle } from './goalert';
import { createGoAlertApi } from './goalert-api';
import { createApp } from './index';
import { createKvAlertStore, type KeyValueNamespace } from './store';
import {
  type PostedSummary,
  type ServiceSummaries,
  serialSummaries,
  serviceKey,
} from './summary';
import { tracedChannel } from './traced';

/** The subset of a Durable Object's state this worker uses. */
type DurableObjectState = {
  storage: {
    get(key: string): Promise<unknown>;
    put(key: string, value: PostedSummary): Promise<void>;
  };
};

/** The subset of a Durable Object namespace binding this worker uses. */
type DurableObjectNamespace = {
  idFromName(name: string): unknown;
  get(id: unknown): {
    fetch(url: string, init: RequestInit): Promise<Response>;
  };
};

/**
 * Cloudflare Worker entrypoint. Config comes from worker bindings
 * (vars + secrets + the KV namespace + the Durable Object namespace); see
 * wrangler.jsonc. For local development outside wrangler, src/server.ts
 * provides the same app under Bun.
 */
type Env = {
  BOT_TOKEN: string;
  CHANNEL_ID: string;
  ACTING_USER_ID: string;
  WEBHOOK_SECRET: string;
  /** GoAlert's public URL; a page bundle's alerts are read from it. */
  GOALERT_URL: string;
  /** Secret: a GoAlert API key bound to UNACKNOWLEDGED_ALERTS_QUERY. */
  GOALERT_API_KEY: string;
  ALERT_MESSAGES: KeyValueNamespace;
  /** One ServiceSummary Durable Object per non-paging GoAlert service. */
  SERVICE_SUMMARIES: DurableObjectNamespace;
  /** Tags exported spans with deployment.environment (matches DD_ENV). */
  ENVIRONMENT: string | undefined;
  /** OTLP/HTTP traces endpoint; unset disables trace export. */
  OTEL_EXPORTER_OTLP_ENDPOINT: string | undefined;
  /** Datadog API key attached to trace exports when the endpoint is a
   * Datadog intake; secret, set via `wrangler secret put DD_API_KEY`. */
  DD_API_KEY: string | undefined;
};

const REQUIRED = [
  'BOT_TOKEN',
  'CHANNEL_ID',
  'ACTING_USER_ID',
  'WEBHOOK_SECRET',
  'GOALERT_URL',
  'GOALERT_API_KEY',
  'ALERT_MESSAGES',
  'SERVICE_SUMMARIES',
] as const satisfies readonly (keyof Env)[];

const SUMMARY_KEY = 'summary';

function channelFor(env: Env) {
  return createAlertChannel({
    channelId: env.CHANNEL_ID,
    botToken: env.BOT_TOKEN,
    actingUserId: env.ACTING_USER_ID,
    env: 'prod',
  });
}

/**
 * Keeps one non-paging service's summary message. All of a service's bundles
 * reach the same instance (by service id), which runs them one at a time, so
 * two bundles arriving together never both post.
 */
class ServiceSummaryObject {
  private readonly summaries: ServiceSummaries;

  constructor(state: DurableObjectState, env: Env) {
    this.summaries = serialSummaries(
      tracedChannel(channelFor(env)),
      () => ({
        get: async () =>
          (await state.storage.get(SUMMARY_KEY)) as PostedSummary | undefined,
        put: (summary) => state.storage.put(SUMMARY_KEY, summary),
      }),
      () => new Date()
    );
  }

  async fetch(request: Request): Promise<Response> {
    const bundle = parseAlertBundle(await request.json());
    return Response.json({ outcome: await this.summaries.upsert(bundle) });
  }
}

/** Summaries kept by each service's Durable Object. */
function durableSummaries(namespace: DurableObjectNamespace): ServiceSummaries {
  return {
    async upsert(bundle) {
      const summary = namespace.get(namespace.idFromName(serviceKey(bundle)));
      const response = await summary.fetch('https://service-summary/upsert', {
        method: 'POST',
        body: JSON.stringify(bundle),
      });
      if (!response.ok) {
        throw new Error(`service summary answered HTTP ${response.status}`);
      }
      const { outcome } = (await response.json()) as {
        outcome: 'summary_posted' | 'summary_edited';
      };
      return outcome;
    },
  };
}

// One app per isolate, so the SDK's cached bot lookup survives across requests.
let app: ReturnType<typeof createApp> | undefined;

function fetch(
  request: Request,
  env: Env,
  ctx: ExecutionContext
): Response | Promise<Response> {
  const missing = REQUIRED.filter((key) => !env[key]);
  if (missing.length > 0) {
    return Response.json(
      { error: `missing worker bindings: ${missing.join(', ')}` },
      { status: 500 }
    );
  }

  app ??= createApp({
    webhookSecret: env.WEBHOOK_SECRET,
    channel: channelFor(env),
    store: createKvAlertStore(env.ALERT_MESSAGES),
    summaries: durableSummaries(env.SERVICE_SUMMARIES),
    goalert: createGoAlertApi({
      baseUrl: env.GOALERT_URL,
      apiKey: env.GOALERT_API_KEY,
    }),
    clock: () => new Date(),
  });

  return app.fetch(request, env, ctx);
}

const traceConfig = (env: Env) =>
  createWorkerTraceConfig({
    serviceName: 'goalert-bot',
    environment: env.ENVIRONMENT ?? 'local',
    tracesUrl: env.OTEL_EXPORTER_OTLP_ENDPOINT,
    tracesHeaders: env.DD_API_KEY
      ? { 'dd-api-key': env.DD_API_KEY }
      : undefined,
  });

// instrument() wraps fetch with a request root span, registers the global
// tracer provider/context manager (which Telemetry.span resolves through),
// propagates traceparent (into the Durable Object fetch too), and flushes
// spans via waitUntil after the response.
export default instrument({ fetch }, traceConfig);

export const ServiceSummary = instrumentDO(ServiceSummaryObject, traceConfig);
