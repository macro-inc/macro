/**
 * A start its configuration stops, before the agent's telemetry would begin:
 * `bin/agent run` still exports one `agent.start.failed` span, to the
 * endpoint the agent would use, then exits 78. Runs `cli.ts` in a process of
 * its own against a collector on loopback.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { z } from 'zod';
import { exitCodes } from '../behavior/context/startup.ts';

type Exported = {
  readonly headers: Readonly<Record<string, string>>;
  readonly body: unknown;
};

const cli = join(import.meta.dir, '..', 'cli.ts');
const setupTrace = '0af7651916cd43dd8448eb211c80319c';
const setupSpan = 'b7ad6b7169203331';
const exported: Exported[] = [];
let collector: ReturnType<typeof Bun.serve> | undefined;
let workspace = '';

beforeAll(async () => {
  collector = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    fetch: async (request) => {
      exported.push({
        headers: Object.fromEntries(request.headers),
        body: await request.json(),
      });
      return Response.json({});
    },
  });
  workspace = await mkdtemp(join(tmpdir(), 'failed-start-'));
  // An owner that isn't a Macro id: the settings are invalid.
  await Bun.write(
    join(workspace, 'agent.json'),
    JSON.stringify({
      owner: 'owner@example.com',
      me: 'macro|agent@example.com',
      name: 'Agent',
      email: 'agent@example.com',
      timeZone: 'UTC',
    })
  );
});

afterAll(async () => {
  await collector?.stop(true);
  await rm(workspace, { recursive: true, force: true });
});

/** `bin/agent <command>` as the computer starts it, exporting to the collector. */
const agent = async (
  command: string,
  endpoint = `http://127.0.0.1:${collector?.port}`
) => {
  const ran = Bun.spawn(['bun', cli, command], {
    env: {
      PATH: process.env.PATH ?? '',
      HOME: process.env.HOME ?? '',
      AGENT_WORKSPACE: workspace,
      MUPPET_CREDENTIALS_FILE: join(workspace, 'agent.env'),
      OTEL_EXPORTER_OTLP_ENDPOINT: endpoint,
      OTEL_EXPORTER_OTLP_HEADERS: 'x-macro-computer-id=computer-1',
      MACRO_COMPUTER_IMAGE: 'macro-box-agent/2026-12-03f',
      MACRO_SETUP_TRACEPARENT: `00-${setupTrace}-${setupSpan}-01`,
    },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  const code = await ran.exited;
  return { code, stderr: await new Response(ran.stderr).text() };
};

const Attributes = z.array(
  z.object({
    key: z.string(),
    value: z.object({ stringValue: z.string().optional() }),
  })
);
/** The part of an OTLP/JSON export this test reads. */
const OtlpExport = z.object({
  resourceSpans: z.array(
    z.object({
      resource: z.object({ attributes: Attributes }),
      scopeSpans: z.array(
        z.object({
          spans: z.array(
            z.object({
              name: z.string(),
              traceId: z.string(),
              parentSpanId: z.string().optional(),
              attributes: Attributes,
              status: z.object({ code: z.number().optional() }).optional(),
            })
          ),
        })
      ),
    })
  ),
});

const text = (attributes: z.infer<typeof Attributes>, key: string) =>
  attributes.find((attribute) => attribute.key === key)?.value.stringValue;

test('a run its agent.json stops exports agent.start.failed, saying why, and exits 78', async () => {
  exported.length = 0;

  const { code, stderr } = await agent('run');

  expect(code).toBe(exitCodes.configuration);
  expect(stderr).toContain("can't start:");
  expect(exported).toHaveLength(1);
  const [request] = exported;
  expect(request?.headers['x-macro-computer-id']).toBe('computer-1');
  const [resourceSpans] = OtlpExport.parse(request?.body).resourceSpans;
  expect(text(resourceSpans?.resource.attributes ?? [], 'macro.agent.id')).toBe(
    'unconfigured'
  );
  // Found by the computer's id too, as the harness's spans are.
  expect(text(resourceSpans?.resource.attributes ?? [], 'computer_id')).toBe(
    'computer-1'
  );
  // And by the image it ran on, as every span of the agent's is.
  expect(text(resourceSpans?.resource.attributes ?? [], 'computer.image')).toBe(
    'macro-box-agent/2026-12-03f'
  );
  const spans = resourceSpans?.scopeSpans.flatMap((scope) => scope.spans);
  expect(spans?.map((span) => span.name)).toEqual(['agent.start.failed']);
  const [failed] = spans ?? [];
  expect(failed?.traceId).toBe(setupTrace);
  expect(failed?.parentSpanId).toBe(setupSpan);
  // OTLP's status code 2 is an error.
  expect(failed?.status?.code).toBe(2);
  expect(text(failed?.attributes ?? [], 'agent.start.failure')).toBe(
    'configuration'
  );
  const message = text(failed?.attributes ?? [], 'error.message');
  expect(message).toContain(`${join(workspace, 'agent.json')} is not valid`);
  expect(message).toContain('owner');
  // Names the key, never its value.
  expect(message).not.toContain('owner@example.com');
});

test('a command other than run exits 78 the same way, and reports nothing', async () => {
  exported.length = 0;

  const { code, stderr } = await agent('list');

  expect(code).toBe(exitCodes.configuration);
  expect(stderr).toContain("can't start:");
  expect(exported).toEqual([]);
});

test('an endpoint the report cannot use still ends the start with 78', async () => {
  const { code, stderr } = await agent('run', 'not a url');

  expect(code).toBe(exitCodes.configuration);
  expect(stderr).toContain("can't start:");
});
