/**
 * The harness's computer events, pulled through the agent's relay with the
 * agent's key: a long poll that claims what is pending (take-over and
 * hand-back), and an acknowledgement once each was handled. An event that is
 * claimed and never acknowledged comes back after the harness's claim
 * lapses, so a handler sees each at least once: it dedupes by id.
 */
import { z } from 'zod';
import { ackRoute, eventsRoute } from './config.ts';
import { ComputerEvent } from './events.ts';

export const Pulled = z.object({
  events: z.array(
    z.object({
      id: z.string().uuid(),
      // An event this runtime can't read yet is still acknowledged, so it isn't pulled forever.
      event: ComputerEvent.or(z.object({ name: z.string() }).passthrough()),
    })
  ),
});
export type Pulled = z.infer<typeof Pulled>;

export type HarnessEvents = {
  /** What is pending, waiting up to `waitMs` for something; throws when the harness can't be asked. */
  readonly pull: (waitMs: number) => Promise<Pulled['events']>;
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
      return Pulled.parse(await response.json()).events;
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
