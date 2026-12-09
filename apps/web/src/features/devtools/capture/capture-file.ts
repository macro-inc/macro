import type { DevtoolsClient, Json } from '@app/lib/devtools';
import { getPlatform } from '@core/util/platform';
import { redactLinkTokens } from '@core/util/telemetryUrl';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import { z } from 'zod';

/** A value read from JSON text is `Json` already, so only its presence is checked. */
const json = z.custom<Json>((value) => value !== undefined);

const eventSchema = z.object({
  seq: z.number(),
  at: z.number(),
  source: z.string(),
  level: z.enum(['debug', 'info', 'warn', 'error']),
  name: z.string(),
  data: json.optional(),
});

/**
 * What devtools saves and opens again: a session recording with the state and
 * events of every source. It holds what was on screen and what the app
 * logged, so it is handled like customer data.
 */
export const captureFileSchema = z.object({
  version: z.literal(1),
  createdAt: z.iso.datetime(),
  app: z.object({
    build: z.string(),
    mode: z.string(),
    platform: z.string(),
    url: z.string(),
  }),
  sources: z.array(
    z.object({
      id: z.string(),
      title: z.string(),
      snapshot: json,
      events: z.array(eventSchema),
    })
  ),
  /** rrweb events, oldest first. A still capture has one full snapshot. */
  rrweb: z.array(json),
});

export type CaptureFile = z.infer<typeof captureFileSchema>;

/** A capture of every source `client` lists, with `rrwebEvents` as its recording. */
export async function buildCapture(
  client: DevtoolsClient,
  rrwebEvents: Json[]
): Promise<CaptureFile> {
  const listed = await client.sources();
  const sources = await Promise.all(
    listed.map(async ({ id, title }) => {
      // A source that cannot answer must not cost the capture the others.
      const snapshot = await ResultAsync.fromPromise(
        client.snapshot(id),
        (error) => error
      )
        .orTee((error) => Telemetry.error(error, { surface: 'devtools' }))
        .unwrapOr(null);
      return { id, title, snapshot, events: await client.events(id) };
    })
  );

  return {
    version: 1,
    createdAt: new Date().toISOString(),
    app: {
      build: import.meta.env.__APP_VERSION__ ?? 'dev',
      mode: import.meta.env.MODE,
      platform: getPlatform(),
      url: redactLinkTokens(window.location.href),
    },
    sources,
    rrweb: rrwebEvents,
  };
}
