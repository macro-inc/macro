/**
 * The image a computer runs (`MACRO_COMPUTER_IMAGE`, from `start-agent`)
 * is on every span the agent's process exports, `agent.start` and
 * `captcha.solve_captcha` included, so a failure can be tied to the code it
 * ran on. Runs the agent's telemetry in a process of its own against a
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

/** The agent's process with `environment`; the names and resource attributes of the spans it exported. */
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
        scope.spans.map((span) => ({
          name: span.name,
          image: resourceSpans.resource.attributes.find(
            (attribute) => attribute.key === 'computer.image'
          )?.value.stringValue,
        }))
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

test("the agent's start and its CAPTCHA solves carry the image the computer runs", async () => {
  const spans = await exported({
    MACRO_COMPUTER_IMAGE: 'macro-box-agent/2026-12-03f',
  });

  expect(spans).toEqual(
    expect.arrayContaining([
      { name: 'agent.start', image: 'macro-box-agent/2026-12-03f' },
      { name: 'captcha.solve_captcha', image: 'macro-box-agent/2026-12-03f' },
    ])
  );
});

test('without an image (a Docker guest, an older image) the spans have none', async () => {
  const spans = await exported({});

  expect(spans).toEqual(
    expect.arrayContaining([
      { name: 'agent.start', image: undefined },
      { name: 'captcha.solve_captcha', image: undefined },
    ])
  );
});
