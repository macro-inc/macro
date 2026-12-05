/**
 * What the agent runs on, as `start-agent` names it (the image, the runtime
 * and the agent's commit), is on every span the agent's process exports,
 * `agent.start` and `captcha.solve_captcha` included, so a failure can be
 * tied to the code it ran on. Runs the agent's telemetry in a process of its own against a
 * collector on loopback.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { join } from 'node:path';
import { z } from 'zod';

const script = join(import.meta.dir, 'computer-image-spans.ts');
const bodies: unknown[] = [];
let collector: ReturnType<typeof Bun.serve> | undefined;

beforeAll(async () => {
  collector = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    fetch: async (request) => {
      bodies.push(await request.json());
      return Response.json({});
    },
  });
});

afterAll(async () => {
  await collector?.stop(true);
});

/** The agent's process with `environment`; each exported span's name and what it says it runs on. */
const exported = async (environment: Record<string, string>) => {
  bodies.length = 0;
  const ran = Bun.spawn(['bun', script], {
    env: {
      PATH: process.env.PATH ?? '',
      HOME: process.env.HOME ?? '',
      OTEL_EXPORTER_OTLP_ENDPOINT: `http://127.0.0.1:${collector?.port}`,
      ...environment,
    },
    stdout: 'pipe',
    stderr: 'pipe',
  });
  expect(await ran.exited).toBe(0);
  return bodies.flatMap((body) =>
    OtlpExport.parse(body).resourceSpans.flatMap((resourceSpans) =>
      resourceSpans.scopeSpans.flatMap((scope) =>
        scope.spans.map((span) => {
          const attribute = (key: string) =>
            resourceSpans.resource.attributes.find(
              (attribute) => attribute.key === key
            )?.value.stringValue;
          return {
            name: span.name,
            image: attribute('computer.image'),
            runtime: attribute('agent.runtime.id'),
            revision: attribute('agent.runtime.revision'),
          };
        })
      )
    )
  );
};

const OtlpExport = z.object({
  resourceSpans: z.array(
    z.object({
      resource: z.object({
        attributes: z.array(
          z.object({
            key: z.string(),
            value: z.object({ stringValue: z.string().optional() }),
          })
        ),
      }),
      scopeSpans: z.array(
        z.object({ spans: z.array(z.object({ name: z.string() })) })
      ),
    })
  ),
});

const runtime = `${'a'.repeat(40)}:${'b'.repeat(64)}`;
const revision = 'c'.repeat(40);

test("the agent's start and its CAPTCHA solves carry the image, runtime and commit the agent runs", async () => {
  const spans = await exported({
    MACRO_COMPUTER_IMAGE: 'macro-box-agent/2026-12-03f',
    MACRO_AGENT_RUNTIME_ID: runtime,
    MACRO_AGENT_RUNTIME_REVISION: revision,
  });

  const runsOn = { image: 'macro-box-agent/2026-12-03f', runtime, revision };
  expect(spans).toEqual(
    expect.arrayContaining([
      { name: 'agent.start', ...runsOn },
      { name: 'captcha.solve_captcha', ...runsOn },
    ])
  );
});

test('without them (a Docker guest, an older image) the spans have none', async () => {
  const spans = await exported({});

  const none = { image: undefined, runtime: undefined, revision: undefined };
  expect(spans).toEqual(
    expect.arrayContaining([
      { name: 'agent.start', ...none },
      { name: 'captcha.solve_captcha', ...none },
    ])
  );
});
