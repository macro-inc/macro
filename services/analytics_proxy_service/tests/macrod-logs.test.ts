import { afterAll, expect, spyOn, test } from 'bun:test';
import { exportSPKI, generateKeyPair, SignJWT } from 'jose';
import app from '../src/index';

const first = await generateKeyPair('EdDSA');
const next = await generateKeyPair('EdDSA');
const firstPublicKey = await exportSPKI(first.publicKey);
const nextPublicKey = await exportSPKI(next.publicKey);
const harnessA = '00000000-0000-0000-0000-000000000001';
const harnessB = '00000000-0000-0000-0000-000000000002';
const computerA = '00000000-0000-0000-0000-000000000011';
const nil = '00000000-0000-0000-0000-000000000000';
const target = 'http://localhost/i/macrod/v1/logs';
const forwarded: { request: Request; body: unknown }[] = [];
let responseStatus = 200;
let responseBody: unknown = {};
let responseOverride: Response | undefined;
const sink = Bun.serve({
  hostname: '127.0.0.1',
  port: 0,
  async fetch(request) {
    forwarded.push({ request, body: await request.json() });
    return (
      responseOverride ??
      Response.json(responseBody, { status: responseStatus })
    );
  },
});
afterAll(() => sink.stop(true));

const env = {
  RATE_LIMITER: { limit: async () => ({ success: true }) },
  MACROD_HARNESS_RATE_LIMITER: { limit: async () => ({ success: true }) },
  OTLP_LOGS_INTAKE_URL: sink.url.origin,
  MACROD_TELEMETRY_PUBLIC_KEYS: JSON.stringify({ first: firstPublicKey }),
  MACROD_TELEMETRY_ENVIRONMENT: 'local',
} as unknown as Env;

const trigger = {
  kind: 'trigger',
  time_unix_ms: Date.now(),
  event_id: '00000000-0000-0000-0000-000000000099',
  work: 'open_and_prompt',
  outcome: 'api_refused',
  api_status: 409,
  elapsed_ms: 100,
  receipt_lag_ms: 2,
  trace_id: '00000000000000000000000000000012',
  session_id: null,
  workspace_prepare_ms: 4,
  create_ms: 95,
  ensure_connected_ms: null,
  prompt_ms: null,
  resumed: false,
  sample_rate: 1,
};
const batch = {
  version: 'v2026.11.27.1',
  os: 'linux',
  arch: 'x86_64',
  records: [trigger],
};

async function assertion(
  harness_id: string,
  computer_id?: string,
  {
    key = first.privateKey,
    kid = 'first',
    env = 'local',
    iss = 'agent-harness-service',
    aud = 'macrod-telemetry',
    expiresIn = 900,
    future = 0,
    jti = crypto.randomUUID(),
    alg = 'EdDSA',
    extraClaims = {},
  } = {}
) {
  const now = Math.floor(Date.now() / 1000) + future;
  return new SignJWT({
    harness_id,
    computer_id,
    env,
    jti: jti || undefined,
    ...extraClaims,
  })
    .setProtectedHeader({ alg, typ: 'JWT', kid })
    .setIssuer(iss)
    .setAudience(aud)
    .setIssuedAt(now)
    .setNotBefore(now)
    .setExpirationTime(now + expiresIn)
    .sign(key);
}

function post(
  token: string | undefined,
  body: unknown = batch,
  bindings: Env = env,
  contentType = 'application/json'
) {
  return app.request(
    target,
    {
      method: 'POST',
      headers: {
        'content-type': contentType,
        'x-macro-computer-id': computerA,
        'x-macro-harness-token': 'synthetic-fixture-harness-token',
        ...(token ? { authorization: `Bearer ${token}` } : {}),
      },
      body: JSON.stringify(body),
    },
    bindings
  );
}

test('fails closed without keys and leaves the public OTLP route in place', async () => {
  const before = forwarded.length;
  const off = { ...env, MACROD_TELEMETRY_PUBLIC_KEYS: undefined };
  expect((await post(undefined, batch, off)).status).toBe(503);
  expect(
    (
      await post(undefined, batch, {
        ...env,
        MACROD_TELEMETRY_PUBLIC_KEYS: '{"first":"malformed"}',
      })
    ).status
  ).toBe(503);
  const preflight = await app.request(
    target,
    {
      method: 'OPTIONS',
      headers: {
        origin: 'https://example.invalid',
        'access-control-request-method': 'POST',
      },
    },
    off
  );
  expect(preflight.headers.has('access-control-allow-origin')).toBe(false);
  expect(forwarded).toHaveLength(before);
  const generic = await app.request(
    'http://localhost/i/otlp/v1/logs',
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: '{"resourceLogs":[]}',
    },
    off
  );
  expect(generic.status).toBe(200);
});

test('rejects unsigned, forged, wrongly scoped, invalid and expired assertions', async () => {
  const before = forwarded.length;
  const valid = await assertion(harnessA);
  const [, claims] = valid.split('.');
  const unsigned = `${btoa(JSON.stringify({ alg: 'none', typ: 'JWT', kid: 'first' }))}.${claims}.`;
  const hmac = new TextEncoder().encode(firstPublicKey);
  const confusion = await new SignJWT({ harness_id: harnessA, env: 'local' })
    .setProtectedHeader({ alg: 'HS256', typ: 'JWT', kid: 'first' })
    .sign(hmac);

  for (const token of [
    undefined,
    unsigned,
    confusion,
    await assertion(harnessA, computerA, { key: next.privateKey }),
    await assertion(harnessA, undefined, { kid: 'unknown' }),
    await assertion(harnessA, undefined, { expiresIn: -1 }),
    await assertion(harnessA, undefined, { expiresIn: 901 }),
    await assertion(harnessA, undefined, { future: 60 }),
    await assertion(harnessA, undefined, { env: 'prod' }),
    await assertion(harnessA, undefined, { iss: 'other-service' }),
    await assertion(harnessA, undefined, { aud: 'other-audience' }),
    await assertion(harnessA, undefined, { jti: '' }),
    await assertion(harnessA, undefined, {
      extraClaims: { unknown_claim: true },
    }),
    'a'.repeat(2048),
  ]) {
    expect((await post(token)).status).toBe(401);
  }
  expect(forwarded).toHaveLength(before);
});

test('rotates public keys and bounds replay to the authenticated harness', async () => {
  const keys = {
    ...env,
    MACROD_TELEMETRY_PUBLIC_KEYS: JSON.stringify({
      first: firstPublicKey,
      next: nextPublicKey,
    }),
  };
  const a = await assertion(harnessA);
  const b = await assertion(harnessB, undefined, {
    key: next.privateKey,
    kid: 'next',
  });
  expect((await post(a, batch, keys)).status).toBe(204);
  expect((await post(b, batch, keys)).status).toBe(204);
  const retired = {
    ...keys,
    MACROD_TELEMETRY_PUBLIC_KEYS: JSON.stringify({ next: nextPublicKey }),
  };
  expect((await post(a, batch, retired)).status).toBe(401);

  const requests = new Map<string, number>();
  const limited = {
    ...keys,
    MACROD_HARNESS_RATE_LIMITER: {
      async limit({ key }: { key: string }) {
        const count = (requests.get(key) ?? 0) + 1;
        requests.set(key, count);
        return { success: count <= 20 };
      },
    },
  };
  for (let request = 0; request < 20; request++) {
    expect((await post(a, batch, limited)).status).toBe(204);
  }
  expect((await post(a, batch, limited)).status).toBe(429);
  expect((await post(b, batch, limited)).status).toBe(204);
});

test('validates every record before forwarding and stamps only verified identity', async () => {
  const before = forwarded.length;
  const paired = await assertion(harnessB);
  const unapproved = 'synthetic-private@example.invalid /private/prompt';
  for (const extra of [
    { prompt: unapproved },
    { email: unapproved },
    { error_message: unapproved },
    { path: unapproved },
    { harness_id: harnessA },
    { computer_id: computerA },
    { kind: 'unknown' },
    { event_id: 'wrong' },
    { event_id: nil },
    { session_id: nil },
    { trace_id: '0'.repeat(32) },
    { elapsed_ms: 86_400_001 },
    { time_unix_ms: Date.now() - 86_400_001 },
    { time_unix_ms: Date.now() + 310_000 },
    { sample_rate: 16 },
  ]) {
    expect(
      (await post(paired, { ...batch, records: [{ ...trigger, ...extra }] }))
        .status
    ).toBe(400);
  }
  expect(
    (await post(paired, { ...batch, version: 'branch/private' })).status
  ).toBe(400);
  expect(
    (
      await post(paired, {
        ...batch,
        records: [
          {
            kind: 'update_download',
            time_unix_ms: Date.now(),
            version: 'v2026.1.1.1',
            bytes: 536_870_913,
            checksum_ok: false,
            result: 'fetch_failed',
          },
        ],
      })
    ).status
  ).toBe(400);
  expect(
    (
      await post(paired, {
        ...batch,
        records: [
          {
            kind: 'stream_reconnect',
            time_unix_ms: Date.now(),
            attempt: 1_000_001,
            reason: 'disconnected',
            backoff_ms: 10,
          },
        ],
      })
    ).status
  ).toBe(400);
  const now = Date.now();
  for (const records of [
    Array(33).fill(trigger),
    [
      {
        kind: 'update_apply',
        time_unix_ms: now,
        from: null,
        to: 'v2026.1.1.1',
        method: 'execve_handoff',
        active_prompts: 10_001,
        result: 'restarted',
      },
    ],
    [
      {
        kind: 'stream_reconnect',
        time_unix_ms: now,
        reason: 'stalled',
        attempt: 1,
        backoff_ms: 3_600_001,
      },
    ],
  ]) {
    expect((await post(paired, { ...batch, records })).status).toBe(400);
  }
  expect((await post(paired, batch, env, 'text/plain')).status).toBe(415);
  expect(
    (await post(paired, { ...batch, padding: 'a'.repeat(24 * 1024) })).status
  ).toBe(413);
  expect(forwarded).toHaveLength(before);

  expect((await post(paired)).status).toBe(204);
  expect((await post(await assertion(harnessA, computerA))).status).toBe(204);
  const [pairedRequest, hostedRequest] = forwarded.slice(before);
  expect(pairedRequest.request.url).toBe(`${sink.url.origin}/v1/logs`);
  for (const name of [
    'authorization',
    'x-macro-harness-token',
    'x-macro-computer-id',
  ]) {
    expect(pairedRequest.request.headers.has(name)).toBe(false);
  }
  expect(JSON.stringify(pairedRequest.body)).toContain(harnessB);
  expect(JSON.stringify(pairedRequest.body)).not.toContain(computerA);
  expect(JSON.stringify(pairedRequest.body)).not.toContain(harnessA);
  expect(JSON.stringify(hostedRequest.body)).toContain(computerA);
  expect(JSON.stringify(hostedRequest.body)).toContain(harnessA);
  expect(JSON.stringify(hostedRequest.body)).not.toContain(harnessB);
});

test('mirrors only rebuilt logs using the Grafana credential', async () => {
  const before = forwarded.length;
  const waits: Promise<unknown>[] = [];
  const jwt = await assertion(harnessA, computerA, { env: 'dev' });
  const bindings: Env = {
    ...env,
    MACROD_TELEMETRY_ENVIRONMENT: 'dev',
    DD_API_KEY: 'synthetic-dd',
    GRAFANA_OTLP_ENDPOINT: sink.url.origin,
    GRAFANA_OTLP_TOKEN: 'synthetic-grafana',
  };
  const result = await app.fetch(
    new Request(target, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        authorization: `Bearer ${jwt}`,
        'x-macro-computer-id': harnessB,
      },
      body: JSON.stringify(batch),
    }),
    bindings,
    { waitUntil: (promise: Promise<unknown>) => waits.push(promise) }
  );
  expect(result.status).toBe(204);
  await Promise.all(waits);
  const [primary, mirror] = forwarded.slice(before);
  expect(primary.request.headers.get('dd-api-key')).toBe('synthetic-dd');
  expect(mirror.request.headers.get('authorization')).toBe(
    'Bearer synthetic-grafana'
  );
  expect(mirror.request.headers.has('dd-api-key')).toBe(false);
  expect(mirror.request.headers.has('x-macro-computer-id')).toBe(false);
  expect(mirror.body).toEqual(primary.body);
  expect(JSON.stringify(mirror.body)).not.toContain(jwt);

  responseStatus = 503;
  try {
    const refused = await post(await assertion(harnessA));
    expect(refused.status).toBe(502);
    expect(await refused.text()).toBe('Log intake unavailable');
  } finally {
    responseStatus = 200;
  }
});

test('acknowledges OTLP partial success and logs only the rejected count', async () => {
  const warn = spyOn(console, 'warn').mockImplementation(() => {});
  responseBody = {
    partialSuccess: {
      rejectedLogRecords: '1',
      errorMessage: 'synthetic-private-sink-detail',
    },
  };
  try {
    const before = forwarded.length;
    const response = await post(await assertion(harnessA), {
      ...batch,
      records: [trigger, trigger],
    });
    expect(response.status).toBe(204);
    expect(await response.text()).toBe('');
    expect(forwarded).toHaveLength(before + 1);
    expect(warn.mock.calls).toEqual([
      [
        'macrod telemetry records partially rejected',
        { rejected_log_records: 1 },
      ],
    ]);
  } finally {
    responseBody = {};
    warn.mockRestore();
  }
});

test('acknowledges successful intake responses with non-JSON or empty bodies', async () => {
  const token = await assertion(harnessA);
  const before = forwarded.length;
  try {
    for (const response of [
      new Response('Logs accepted', { status: 202 }),
      new Response(null, { status: 204 }),
    ]) {
      responseOverride = response;
      const result = await post(token);
      expect(result.status).toBe(204);
      expect(await result.text()).toBe('');
    }
    expect(forwarded).toHaveLength(before + 2);
  } finally {
    responseOverride = undefined;
  }
});

test('rejects oversized streamed bodies with 413 before forwarding', async () => {
  const token = await assertion(harnessA);
  const before = forwarded.length;
  const request = new Request(target, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'transfer-encoding': 'chunked',
      authorization: `Bearer ${token}`,
    },
    body: new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(new Uint8Array(20 * 1024));
        controller.enqueue(new Uint8Array(5 * 1024));
        controller.close();
      },
    }),
  });
  expect(request.headers.has('content-length')).toBe(false);
  expect((await app.fetch(request, env)).status).toBe(413);
  expect(forwarded).toHaveLength(before);
});
