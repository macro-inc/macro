/**
 * The harness's broadcasts, pulled through the agent's relay with the
 * agent's key: a long poll for what is pending, and an acknowledgement once
 * each was handled. One never acknowledged comes back on the next pull.
 */
import { z } from 'zod';
import { Delivery } from './broadcast.ts';
import { ackRoute, pullRoute } from './config.ts';

const Pulled = z.object({ broadcasts: z.array(z.unknown()) });

/** Why the harness refused, from its JSON error body, when it says. */
const Refusal = z.object({ error: z.object({ type: z.string() }) });

/** What a pull returned: the deliveries it could read, and how many it couldn't (they come back, unacknowledged). */
export type Pull = {
  readonly deliveries: readonly Delivery[];
  readonly unreadable: number;
};

export type Broadcasts = {
  /** What is pending, waiting up to `waitMs` for something; throws when the harness can't be asked. */
  readonly pull: (waitMs: number) => Promise<Pull>;
  readonly ack: (ids: readonly string[]) => Promise<void>;
};

type Relay = { readonly url: string; readonly token: string };

const refused = async (what: string, response: Response): Promise<Error> => {
  const body = await response.json().catch(() => undefined);
  const read = Refusal.safeParse(body);
  return new Error(
    `broadcasts: ${what} answered ${response.status}${read.success ? ` ${read.data.error.type}` : ''}`
  );
};

export const harnessBroadcasts = ({
  relay,
  fetch: send,
}: {
  readonly relay: () => Promise<Relay>;
  readonly fetch: (request: Request) => Promise<Response>;
}): Broadcasts => {
  const post = async (route: string, body: object): Promise<Response> => {
    const { url, token } = await relay();
    return send(
      new Request(`${url.replace(/\/+$/, '')}/${route}`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${token}`,
          'content-type': 'application/json',
        },
        body: JSON.stringify(body),
      })
    );
  };
  return {
    pull: async (waitMs) => {
      const response = await post(pullRoute, { wait_ms: waitMs });
      if (!response.ok) throw await refused('pull', response);
      const all = Pulled.parse(await response.json()).broadcasts;
      const deliveries = all.flatMap((one) => {
        const read = Delivery.safeParse(one);
        return read.success ? [read.data] : [];
      });
      return { deliveries, unreadable: all.length - deliveries.length };
    },
    ack: async (ids) => {
      if (ids.length === 0) return;
      const response = await post(ackRoute, { ids });
      if (!response.ok) throw await refused('ack', response);
    },
  };
};
