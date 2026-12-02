/**
 * The teammate's rows in the harness's work log, which its Activity tab
 * reads: `POST /brain/teammate/work-log` through the agent's relay with its
 * key. The row's time is the server's.
 */
import { createHash } from 'node:crypto';
import type { Relayed } from './index.ts';

/** The most JSON bytes a row's detail may take; the harness refuses more. */
export const maxDetailBytes = 2048;

/** A row to write. Only the kinds the runtime writes from here. */
export type WorkLogRow = {
  /** Writing the same id twice writes one row. */
  readonly id: string;
  readonly kind: 'tests';
  readonly summary: string;
  readonly detail: object;
};

/** What a write came to; a refusal is a value, never a throw. */
export type Written = 'written' | 'refused';

/** A stable UUID for `text`, so a retried write is the same row. */
export const idOf = (text: string): string => {
  const hex = createHash('sha256').update(text).digest('hex').slice(0, 32);
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-4${hex.slice(13, 16)}-8${hex.slice(17, 20)}-${hex.slice(20, 32)}`;
};

/** The route, on the relay. */
const route = 'brain/teammate/work-log';

/** Writes a row through the relay. */
export const writeWorkLog = async (
  relay: () => Promise<Relayed>,
  send: (request: Request) => Promise<Response>,
  row: WorkLogRow
): Promise<Written> => {
  try {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url.replace(/\/+$/, '')}/${route}`, {
        method: 'POST',
        headers: {
          authorization: `Bearer ${token}`,
          'content-type': 'application/json',
        },
        body: JSON.stringify({ ...row, entities: [] }),
      })
    );
    return response.ok ? 'written' : 'refused';
  } catch {
    return 'refused';
  }
};
