/**
 * Seals on origins: an HMAC with a key only the agent's own process holds,
 * derived from its Macro key (a credential no script, call or model run is
 * given), so it outlives a restart and is never written anywhere. A seal is
 * bound to what it is attached to (`Seals`). Any other process has no key:
 * it can pass a sealed origin on, or ask the agent's process to seal for its
 * wake, but never make one.
 */
import { createHmac, hkdfSync, timingSafeEqual } from 'node:crypto';
import {
  type HandedBy,
  HandedBy as HandedBySchema,
  type Seals,
} from '../agent/origin.ts';

/** The text a seal is made over: what it is bound to, and the origin as its schema writes it. */
export const sealedText = (origin: HandedBy, bound: string): string =>
  JSON.stringify([bound, HandedBySchema.parse(origin)]);

const keyBytes = 32;
/** What the key is derived for, so it is good for nothing else. */
const purpose = 'macro-teammate/origin-seal/v1';

const mac = (key: Uint8Array, text: string): string =>
  createHmac('sha256', key).update(text).digest('base64url');

/** The seal key, derived from a secret the agent's process alone holds. */
export const sealKeyFrom = (secret: string): Uint8Array =>
  new Uint8Array(hkdfSync('sha256', secret, '', purpose, keyBytes));

/**
 * Seals made with the key `key` gives (read once, when first needed); with
 * none (any process but the agent's own), nothing is sealed and nothing
 * verifies.
 */
export const seals = (key: (() => Promise<Uint8Array>) | undefined): Seals => {
  let held: Promise<Uint8Array> | undefined;
  const keyNow = () => {
    if (key === undefined) return undefined;
    held ??= key();
    return held;
  };
  return {
    seal: async (origin, bound) => {
      const using = keyNow();
      return using === undefined
        ? { origin }
        : { origin, seal: mac(await using, sealedText(origin, bound)) };
    },
    verify: async ({ origin, seal }, bound) => {
      const using = keyNow();
      if (using === undefined || seal === undefined) return false;
      const expected = Buffer.from(mac(await using, sealedText(origin, bound)));
      const given = Buffer.from(seal);
      return (
        given.length === expected.length && timingSafeEqual(given, expected)
      );
    },
  };
};
