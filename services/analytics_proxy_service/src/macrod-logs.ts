import { Hono } from 'hono';
import { bodyLimit } from 'hono/body-limit';
import { decodeProtectedHeader, importSPKI, jwtVerify } from 'jose';
import { z } from 'zod';

const audience = 'macrod-telemetry';
const issuer = 'agent-harness-service';
const clockTolerance = 30;
const maximumLifetimeSeconds = 900;
const maximumRequestBytes = 24 * 1024;

const uuid = z
  .string()
  .regex(/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/)
  .refine((value) => value !== '00000000-0000-0000-0000-000000000000');
const keyId = z.string().regex(/^[a-z0-9_-]{1,32}$/);
const jwtHeader = z.strictObject({
  alg: z.literal('EdDSA'),
  typ: z.literal('JWT'),
  kid: keyId,
});
const deployment = z.enum(['local', 'dev', 'prod']);
const epochSeconds = z.number().int().positive();
const claimsSchema = z.strictObject({
  iss: z.literal(issuer),
  aud: z.literal(audience),
  env: deployment,
  harness_id: uuid,
  computer_id: uuid.optional(),
  iat: epochSeconds,
  nbf: epochSeconds,
  exp: epochSeconds,
  jti: uuid.refine((value) => value[14] === '4' && /^[89ab]$/.test(value[19])),
});

const releaseTag = z
  .string()
  .regex(
    /^v20[2-9][0-9]\.(0?[1-9]|1[0-2])\.(0?[1-9]|[12][0-9]|3[01])\.(0|[1-9][0-9]{0,4})$/
  );
const crateVersion = z
  .string()
  .regex(/^(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$/);
const version = z.union([releaseTag, crateVersion, z.literal('dev')]);
const boundedInt = (max: number) => z.number().int().min(0).max(max);
const milliseconds = boundedInt(86_400_000);
// OTLP encodes time_unix_nano as a uint64.
const time = { time_unix_ms: boundedInt(18_446_744_073_709).min(1) };
const triggerOutcome = z.enum([
  'ok',
  'skipped',
  'workspace',
  'api_unreachable',
  'api_refused',
  'api_conflict',
  'dial',
]);
const failureSeverity = { severityNumber: 17, severityText: 'ERROR' };
const warningSeverity = { severityNumber: 13, severityText: 'WARN' };
const infoSeverity = { severityNumber: 9, severityText: 'INFO' };
const recordSchema = z.discriminatedUnion('kind', [
  z.strictObject({
    ...time,
    kind: z.literal('trigger'),
    event_id: uuid,
    work: z
      .enum(['open_and_prompt', 'open_requested', 'prompt_existing'])
      .nullable(),
    outcome: triggerOutcome,
    api_status: z.number().int().min(100).max(599).nullable(),
    elapsed_ms: milliseconds,
    receipt_lag_ms: milliseconds.nullable(),
    trace_id: z
      .string()
      .regex(/^[0-9a-f]{32}$/)
      .refine((value) => value !== '0'.repeat(32))
      .nullable(),
    session_id: uuid.nullable(),
    workspace_prepare_ms: milliseconds.nullable(),
    create_ms: milliseconds.nullable(),
    ensure_connected_ms: milliseconds.nullable(),
    prompt_ms: milliseconds.nullable(),
    resumed: z.boolean(),
    sample_rate: z.union([z.literal(1), z.literal(16)]),
  }),
  z.strictObject({
    ...time,
    kind: z.literal('stream_reconnect'),
    reason: z.enum([
      'start_timeout',
      'stalled',
      'disconnected',
      'credentials_refused',
    ]),
    attempt: boundedInt(1_000_000).min(1),
    backoff_ms: boundedInt(3_600_000),
  }),
  z.strictObject({
    ...time,
    kind: z.literal('startup'),
    mode: z.enum(['panel', 'service']),
    release_tag_present: z.boolean(),
    from_handoff: z.boolean(),
    updates_enabled: z.boolean(),
  }),
  z.strictObject({
    ...time,
    kind: z.literal('update_check'),
    current: releaseTag,
    latest: releaseTag.nullable(),
    outcome: z.enum([
      'up_to_date',
      'newer',
      'no_asset',
      'unrecognized_tag',
      'failed',
    ]),
  }),
  z.strictObject({
    ...time,
    kind: z.literal('update_download'),
    version: releaseTag,
    bytes: boundedInt(536_870_912),
    checksum_ok: z.boolean(),
    result: z.enum([
      'staged',
      'fetch_failed',
      'checksum_failed',
      'stage_failed',
      'smoke_test_failed',
    ]),
  }),
  z.strictObject({
    ...time,
    kind: z.literal('update_apply'),
    from: releaseTag.nullable(),
    to: releaseTag,
    method: z.enum(['execve_handoff', 'fresh_agent_fallback', 'next_launch']),
    active_prompts: boundedInt(10_000),
    result: z.enum([
      'restarted',
      'restart_failed',
      'swap_failed',
      'installed',
      'install_failed',
    ]),
  }),
]);

const batchSchema = z.strictObject({
  version,
  os: z.enum(['linux', 'macos', 'windows']),
  arch: z.enum(['x86_64', 'aarch64']),
  records: z.array(recordSchema).min(1).max(32),
});

type Claims = z.infer<typeof claimsSchema>;
type Batch = z.infer<typeof batchSchema>;
type Record = Batch['records'][number];

function attribute(key: string, value: string | number | boolean) {
  if (typeof value === 'number')
    return { key, value: { intValue: String(value) } };
  if (typeof value === 'boolean') return { key, value: { boolValue: value } };
  return { key, value: { stringValue: value } };
}

function severity(record: Record) {
  switch (record.kind) {
    case 'trigger':
      return record.outcome === 'ok' || record.outcome === 'skipped'
        ? infoSeverity
        : failureSeverity;
    case 'stream_reconnect':
      return warningSeverity;
    case 'startup':
      return infoSeverity;
    case 'update_check':
      return record.outcome === 'failed' ? failureSeverity : infoSeverity;
    case 'update_download':
      return record.result === 'staged' ? infoSeverity : failureSeverity;
    case 'update_apply':
      return record.result === 'restarted' || record.result === 'installed'
        ? infoSeverity
        : failureSeverity;
  }
}

function otlp(batch: Batch, identity: Claims, observed: number) {
  return {
    resourceLogs: [
      {
        resource: {
          attributes: [
            attribute('service.name', 'macrod'),
            attribute('service.version', batch.version),
            attribute('os.type', batch.os),
            attribute('host.arch', batch.arch),
            attribute('deployment.environment', identity.env),
            attribute('harness.id', identity.harness_id),
            ...(identity.computer_id
              ? [attribute('computer.id', identity.computer_id)]
              : []),
          ],
        },
        scopeLogs: [
          {
            scope: { name: 'macrod.operational', version: '1' },
            logRecords: batch.records.map((record) => {
              const { time_unix_ms, kind, ...fields } = record;
              const traceId =
                'trace_id' in fields ? fields.trace_id : undefined;
              const attributes = Object.entries(fields).flatMap(
                ([key, value]) =>
                  value === null || key === 'trace_id'
                    ? []
                    : [
                        attribute(
                          key === 'sample_rate'
                            ? 'macro.sampling.denominator'
                            : key,
                          value
                        ),
                      ]
              );
              return {
                timeUnixNano: String(BigInt(time_unix_ms) * 1_000_000n),
                observedTimeUnixNano: String(BigInt(observed) * 1_000_000n),
                body: { stringValue: `macrod.${kind}` },
                ...severity(record),
                ...(traceId ? { traceId } : {}),
                attributes,
              };
            }),
          },
        ],
      },
    ],
  };
}

let cachedKeys:
  | { config: string; load: Promise<Map<string, CryptoKey> | undefined> }
  | undefined;

async function importKeys(
  config: string
): Promise<Map<string, CryptoKey> | undefined> {
  try {
    const entries = Object.entries(
      z.record(keyId, z.string().max(512)).parse(JSON.parse(config))
    );
    if (entries.length < 1 || entries.length > 2) return undefined;
    return new Map(
      await Promise.all(
        entries.map(
          async ([kid, pem]) => [kid, await importSPKI(pem, 'EdDSA')] as const
        )
      )
    );
  } catch {
    return undefined;
  }
}

function activeKeys(config: string | undefined) {
  if (!config || config.length > 4096) return undefined;
  if (cachedKeys?.config !== config)
    cachedKeys = { config, load: importKeys(config) };
  return cachedKeys.load;
}

async function verifyAssertion(
  authorization: string | undefined,
  keys: Map<string, CryptoKey>,
  environment: string
) {
  if (!authorization?.startsWith('Bearer ') || authorization.length > 2048)
    return undefined;
  const token = authorization.slice(7);
  try {
    const { kid } = jwtHeader.parse(decodeProtectedHeader(token));
    const key = keys.get(kid);
    if (!key) return undefined;
    const { payload } = await jwtVerify(token, key, {
      algorithms: ['EdDSA'],
      audience,
      issuer,
      clockTolerance,
      maxTokenAge: maximumLifetimeSeconds,
    });
    const identity = claimsSchema.parse(payload);
    const lifetime = identity.exp - identity.iat;
    if (
      lifetime > 0 &&
      lifetime <= maximumLifetimeSeconds &&
      identity.exp > Math.floor(Date.now() / 1000) &&
      identity.nbf === identity.iat &&
      identity.env === environment
    )
      return identity;
  } catch {
    return undefined;
  }
}

async function forward(
  body: string,
  env: Env,
  recordCount: number
): Promise<boolean> {
  const headers = new Headers({ 'content-type': 'application/json' });
  if (env.DD_API_KEY) headers.set('dd-api-key', env.DD_API_KEY);
  try {
    const upstream = await fetch(`${env.OTLP_LOGS_INTAKE_URL}/v1/logs`, {
      method: 'POST',
      headers,
      body,
      redirect: 'manual',
      signal: AbortSignal.timeout(4000),
    });
    if (!upstream.ok) {
      await upstream.body?.cancel();
      return false;
    }
    // A 2xx acknowledges the batch. Read partial-success details when available.
    const response = await upstream
      .json<{ partialSuccess?: { rejectedLogRecords?: unknown } }>()
      .catch(() => undefined);
    const reported = response?.partialSuccess?.rejectedLogRecords;
    const rejected =
      typeof reported === 'number' || typeof reported === 'string'
        ? Number(reported)
        : 0;
    if (Number.isSafeInteger(rejected) && rejected > 0) {
      console.warn('macrod telemetry records partially rejected', {
        rejected_log_records: Math.min(rejected, recordCount),
      });
    }
    // OTLP partial success must not retry the records the sink accepted.
    return true;
  } catch {
    return false;
  }
}

const enforceBodyLimit = bodyLimit({ maxSize: maximumRequestBytes });

function validBatch(batch: Batch, now: number): boolean {
  return batch.records.every((record) => {
    const age = now - record.time_unix_ms;
    if (age > 86_400_000 || age < -300_000) return false;
    if (record.kind !== 'trigger') return true;
    const success = record.outcome === 'ok' || record.outcome === 'skipped';
    return record.sample_rate === (success ? 16 : 1);
  });
}

type Mirror = (
  request: Request,
  endpoint: string,
  path: string,
  token: string
) => Promise<void>;

export function macrodLogs(mirror: Mirror) {
  const app = new Hono<{ Bindings: Env; Variables: { identity: Claims } }>();
  app.post(
    '/',
    async (c, next) => {
      const environment = deployment.safeParse(
        c.env.MACROD_TELEMETRY_ENVIRONMENT
      );
      const keys = await activeKeys(c.env.MACROD_TELEMETRY_PUBLIC_KEYS);
      if (!keys || !environment.success) return c.text('Unavailable', 503);
      const identity = await verifyAssertion(
        c.req.header('Authorization'),
        keys,
        environment.data
      );
      if (!identity) return c.text('Unauthorized', 401);
      const { success } = await c.env.MACROD_HARNESS_RATE_LIMITER.limit({
        key: identity.harness_id,
      });
      if (!success) return c.text('Too Many Requests', 429);
      if (
        c.req.header('content-type')?.split(';')[0]?.trim() !==
        'application/json'
      ) {
        return c.text('Unsupported Media Type', 415);
      }
      c.set('identity', identity);
      await next();
    },
    enforceBodyLimit,
    async (c) => {
      const data = batchSchema.safeParse(
        await c.req.json().catch(() => undefined)
      );
      const now = Date.now();
      if (!data.success || !validBatch(data.data, now))
        return c.text('Invalid macrod log batch', 400);
      const body = JSON.stringify(otlp(data.data, c.get('identity'), now));
      if (!(await forward(body, c.env, data.data.records.length)))
        return c.text('Log intake unavailable', 502);

      const { GRAFANA_OTLP_ENDPOINT: endpoint, GRAFANA_OTLP_TOKEN: token } =
        c.env;
      if (c.get('identity').env === 'dev' && endpoint && token) {
        const request = new Request('https://localhost/v1/logs', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body,
        });
        c.executionCtx.waitUntil(mirror(request, endpoint, '/v1/logs', token));
      }
      return c.body(null, 204);
    }
  );
  return app;
}
