/**
 * The harness's broadcasts, called from the agent's own process with its
 * own key (`Base.brain`): a long poll for what is pending and the standing
 * stop or resume, and an acknowledgement once each was handled. One never
 * acknowledged comes back on the next pull.
 */
import { z } from 'zod';
import { Delivery, Standing } from './broadcast.ts';
import { ackBatch, ackRoute, pullRoute } from './config.ts';

const Pulled = z.object({
  broadcasts: z.array(z.unknown()),
  standing: Standing,
});

/** The id of a delivery that can't be read otherwise, so it can still be acknowledged. */
const WithId = z.object({ id: z.string().min(1) });

/** Why the harness refused, from its JSON error body, when it says. */
const Refusal = z.object({ error: z.object({ type: z.string() }) });

/** What a pull returned. */
export type Pull = {
  readonly deliveries: readonly Delivery[];
  /** Ids of deliveries that can't be read: acknowledged, so they don't come back forever. */
  readonly unreadable: readonly string[];
  readonly standing: Standing;
  /** How many it held, readable or not. */
  readonly received: number;
};

export type Broadcasts = {
  /** What is pending, waiting up to `waitMs` for something; throws when the harness can't be asked. */
  readonly pull: (waitMs: number) => Promise<Pull>;
  readonly ack: (ids: readonly string[]) => Promise<void>;
};

type Brain = { readonly url: string; readonly apiKey: string };

const refused = async (what: string, response: Response): Promise<Error> => {
  const body = await response.json().catch(() => undefined);
  const read = Refusal.safeParse(body);
  return new Error(
    `broadcasts: ${what} answered ${response.status}${read.success ? ` ${read.data.error.type}` : ''}`
  );
};

export const harnessBroadcasts = ({
  brain,
  fetch: send,
}: {
  readonly brain: () => Promise<Brain>;
  readonly fetch: (request: Request) => Promise<Response>;
}): Broadcasts => {
  const post = async (route: string, body: object): Promise<Response> => {
    const { url, apiKey } = await brain();
    return send(
      new Request(`${url.replace(/\/+$/, '')}/${route}`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${apiKey}`,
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
      const { broadcasts, standing } = Pulled.parse(await response.json());
      const deliveries: Delivery[] = [];
      const unreadable: string[] = [];
      for (const one of broadcasts) {
        const read = Delivery.safeParse(one);
        if (read.success) deliveries.push(read.data);
        else {
          // One with no id can't be acknowledged at all; it is dropped here.
          const id = WithId.safeParse(one);
          if (id.success) unreadable.push(id.data.id);
        }
      }
      return {
        deliveries,
        unreadable,
        standing,
        received: broadcasts.length,
      };
    },
    ack: async (ids) => {
      for (let at = 0; at < ids.length; at += ackBatch) {
        const response = await post(ackRoute, {
          ids: ids.slice(at, at + ackBatch),
        });
        if (!response.ok) throw await refused('ack', response);
      }
    },
  };
};
