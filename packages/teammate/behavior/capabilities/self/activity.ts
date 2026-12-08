/**
 * The teammate's self changes in its Activity tab, through the harness's
 * work log: a row for each change it lands, and the requests its team makes
 * there to revert one. The harness's routes, reached through the agent's
 * relay with its key: `POST /brain/teammate/work-log` and
 * `GET /brain/teammate/work-log/revert-requests`.
 */
import { z } from 'zod';

const writeRoute = 'brain/teammate/work-log';
const requestsRoute = 'brain/teammate/work-log/revert-requests';

export type Relayed = {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly fetch: (request: Request) => Promise<Response>;
};

/** One file a change touched, by its git blob before and after (null: it didn't exist). */
export type FileChange = {
  readonly path: string;
  readonly before: string | null;
  readonly after: string | null;
};

/** A self change as its Activity row carries it: the diff is the blobs, read from the repository. */
export type SelfChangeRow = {
  /** The change's id, which a revert request names. */
  readonly id: string;
  readonly why: string;
  readonly cause: string;
  readonly files: readonly FileChange[];
};

const url = (base: string, route: string) =>
  `${base.replace(/\/+$/, '')}/${route}`;

/** The row's one-line summary, for the Activity tab. */
export const summaryOf = (row: SelfChangeRow): string =>
  `Changed ${row.files.map((file) => file.path).join(', ')}: ${row.why}`.slice(
    0,
    2000
  );

/** Writes the change's Activity row; a refusal is a value, never a throw. */
export const postSelfChange = async (
  { relay, fetch }: Relayed,
  row: SelfChangeRow
): Promise<'written' | 'refused'> => {
  try {
    const { url: base, token } = await relay();
    const response = await fetch(
      new Request(url(base, writeRoute), {
        method: 'POST',
        headers: {
          authorization: `Bearer ${token}`,
          'content-type': 'application/json',
        },
        body: JSON.stringify({
          id: row.id,
          kind: 'selfChange',
          summary: summaryOf(row),
          detail: { cause: row.cause, files: row.files },
          entities: [],
        }),
      })
    );
    return response.ok ? 'written' : 'refused';
  } catch {
    return 'refused';
  }
};

/** A request to revert a change, as the harness lists it. */
export type RevertRequest = {
  /** The self change to revert. */
  readonly change: string;
  /** Who asked: a Macro user id. */
  readonly by: string;
};

const Requests = z.object({
  requests: z.array(
    z.object({
      detail: z.object({ selfChange: z.string(), by: z.string() }).nullable(),
    })
  ),
});

/** The revert requests among the teammate's newest Activity rows. */
export const revertRequests = async ({
  relay,
  fetch,
}: Relayed): Promise<readonly RevertRequest[]> => {
  const { url: base, token } = await relay();
  const response = await fetch(
    new Request(url(base, requestsRoute), {
      headers: { authorization: `Bearer ${token}` },
    })
  );
  if (!response.ok)
    throw new Error(
      `the harness answered ${response.status} for revert requests`
    );
  return Requests.parse(await response.json()).requests.flatMap(({ detail }) =>
    detail === null ? [] : [{ change: detail.selfChange, by: detail.by }]
  );
};
