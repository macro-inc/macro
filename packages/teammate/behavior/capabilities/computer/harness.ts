/**
 * The harness's computer events, pulled through the agent's relay with the
 * agent's key: a long poll that claims what is pending (take-over and
 * hand-back), and an acknowledgement once each was handled. An event that is
 * claimed and never acknowledged comes back after the harness's claim
 * lapses, so a handler sees each at least once: it dedupes by id.
 */
import { z } from 'zod';
import { ackRoute, eventsRoute } from './config.ts';

/** One pulled event as the harness sends it; the event itself is read by the handler, so one this runtime doesn't know is still acknowledged. */
export const PulledEvent = z.object({
  id: z.string().min(1),
  /** The span that recorded it at the harness (W3C `traceparent`), so the agent's handling joins that trace. */
  traceparent: z
    .string()
    .regex(/^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/)
    .optional()
    .catch(undefined),
  event: z.object({ name: z.string() }).passthrough(),
});
export type PulledEvent = z.infer<typeof PulledEvent>;

const Pulled = z.object({ events: z.array(z.unknown()) });

/** What a pull returned: the events it could read, and how many it couldn't (no id: they come back once their claim lapses). */
export type Pull = {
  readonly events: readonly PulledEvent[];
  readonly unreadable: number;
};

export type HarnessEvents = {
  /** What is pending, waiting up to `waitMs` for something; throws when the harness can't be asked. */
  readonly pull: (waitMs: number) => Promise<Pull>;
  readonly ack: (ids: readonly string[]) => Promise<void>;
};

type Relay = { readonly url: string; readonly token: string };

export const harnessEvents = ({
  relay,
  fetch: send,
}: {
  readonly relay: () => Promise<Relay>;
  readonly fetch: (request: Request) => Promise<Response>;
}): HarnessEvents => {
  const at = async (route: string): Promise<{ url: string; token: string }> => {
    const { url, token } = await relay();
    return { url: `${url.replace(/\/+$/, '')}/${route}`, token };
  };
  return {
    pull: async (waitMs) => {
      const { url, token } = await at(eventsRoute);
      const response = await send(
        new Request(`${url}?wait_ms=${waitMs}`, {
          headers: { authorization: `Bearer ${token}` },
        })
      );
      if (!response.ok)
        throw new Error(`computer events: harness answered ${response.status}`);
      const all = Pulled.parse(await response.json()).events;
      const events = all.flatMap((one) => {
        const read = PulledEvent.safeParse(one);
        return read.success ? [read.data] : [];
      });
      return { events, unreadable: all.length - events.length };
    },
    ack: async (ids) => {
      if (ids.length === 0) return;
      const { url, token } = await at(ackRoute);
      const response = await send(
        new Request(url, {
          method: 'POST',
          headers: {
            authorization: `Bearer ${token}`,
            'content-type': 'application/json',
          },
          body: JSON.stringify({ ids }),
        })
      );
      if (!response.ok)
        throw new Error(`computer events: ack answered ${response.status}`);
    },
  };
};
