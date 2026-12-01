/**
 * Seals on origins: an HMAC with a key only the agent's own process holds,
 * made fresh at each start and never written anywhere. A script's process,
 * a call's process and anything a model writes get none, so they can pass a
 * sealed origin on but never make one. Work set before a restart loses its
 * seal and counts as unverified: the safe way to fail.
 */
import { createHmac, randomBytes, timingSafeEqual } from 'node:crypto';
import { type Seals, sealedText } from '../agent/origin.ts';

const keyBytes = 32;

const mac = (key: Uint8Array, text: string): string =>
  createHmac('sha256', key).update(text).digest('base64url');

/** Seals made with this key; with none (any process but the agent's own), nothing is sealed. */
export const seals = (key: Uint8Array | undefined): Seals => ({
  seal: (origin) =>
    key === undefined
      ? { origin }
      : { origin, seal: mac(key, sealedText(origin)) },
  verify: ({ origin, seal }) => {
    if (key === undefined || seal === undefined) return false;
    const expected = Buffer.from(mac(key, sealedText(origin)));
    const given = Buffer.from(seal);
    return given.length === expected.length && timingSafeEqual(given, expected);
  },
});

/** A fresh key, for the agent's own process. */
export const sealKey = (): Uint8Array => randomBytes(keyBytes);
