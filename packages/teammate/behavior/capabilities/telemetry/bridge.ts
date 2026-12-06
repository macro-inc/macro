/**
 * How a script reads the agent's spans. The agent's process keeps the ring
 * (`Base.ring`); a script runs in a process of its own, so it reads the ring
 * over the relay at `/local/telemetry/recent`, behind the relay's
 * capability, as it reaches the browser.
 */
import {
  type Filter,
  FilterSchema,
  type SpanReader,
  type SpanRecord,
  SpanRecordSchema,
} from '@macro-inc/muppet/utilities/telemetry';
import { z } from 'zod';

/** The name the agent's process serves its spans under (`/local/telemetry`). */
export const routeName = 'telemetry';
const recentPath = 'recent';

const AnswerSchema = z.union([
  z.object({ ok: z.literal(true), spans: z.array(SpanRecordSchema) }),
  z.object({ ok: z.literal(false), error: z.string() }),
]);

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

/** The agent's side: serves `/local/telemetry/recent` from its ring. */
export const telemetryHandler =
  (ring: SpanReader) =>
  async (request: Request): Promise<Response> => {
    const path = new URL(request.url).pathname.split('/').slice(3).join('/');
    if (path !== recentPath)
      return json(404, { ok: false, error: 'no such telemetry route' });
    if (request.method !== 'POST')
      return json(405, { ok: false, error: 'reading spans takes POST' });
    const parsed = FilterSchema.safeParse(
      await request.json().catch(() => undefined)
    );
    if (!parsed.success)
      return json(400, {
        ok: false,
        error: `not a span filter: ${parsed.error.message}`,
      });
    try {
      return json(200, { ok: true, spans: await ring.recent(parsed.data) });
    } catch (error) {
      // A bad `since` is the script's to fix: say what was wrong.
      return json(200, {
        ok: false,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  };

/**
 * The script's side: reads the agent's ring over the relay. Untraced on
 * purpose, unlike the browser's bridge: reading spans makes none, so a read
 * never shows up in what it reads.
 */
export const telemetryClient = ({
  relay,
  keyHeader,
  send,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  /** The header the relay's capability travels in. */
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
}): SpanReader => ({
  recent: async (filter: Filter = {}): Promise<readonly SpanRecord[]> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url}/local/${routeName}/${recentPath}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json', [keyHeader]: token },
        body: JSON.stringify(filter),
      })
    );
    const answer = AnswerSchema.safeParse(
      await response.json().catch(() => undefined)
    );
    if (!answer.success)
      throw new Error(
        `your agent's process didn't answer for its spans (HTTP ${response.status})`
      );
    if (!answer.data.ok) throw new Error(answer.data.error);
    return answer.data.spans;
  },
});
