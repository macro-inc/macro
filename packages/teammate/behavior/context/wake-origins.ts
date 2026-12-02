/**
 * Each running wake's origin, in memory, with a random token per wake its
 * scripts' processes ask with (`origin-seal.ts`), and the origins told
 * ahead by request (a job's run).
 */
import { randomUUID } from 'node:crypto';
import type { Origin, WakeOrigins } from '../agent/origin.ts';

/** Running wakes' origins, in memory. */
export const wakeOrigins = (): WakeOrigins => {
  const running = new Map<
    string,
    { readonly origin: Origin; readonly token: string }
  >();
  const tokens = new Map<string, string>();
  const ahead = new Map<string, Origin>();
  return {
    set: (wakeId, origin) => {
      const token = randomUUID();
      running.set(wakeId, { origin, token });
      tokens.set(token, wakeId);
    },
    delete: (wakeId) => {
      const known = running.get(wakeId);
      if (known !== undefined) tokens.delete(known.token);
      running.delete(wakeId);
    },
    tokenOf: (wakeId) => running.get(wakeId)?.token,
    byToken: (token) => {
      const wakeId = tokens.get(token);
      return wakeId === undefined ? undefined : running.get(wakeId)?.origin;
    },
    expect: (request, origin) => {
      ahead.set(request, origin);
    },
    expected: (request) => {
      const origin = ahead.get(request);
      ahead.delete(request);
      return origin;
    },
    forget: (request) => {
      ahead.delete(request);
    },
  };
};
