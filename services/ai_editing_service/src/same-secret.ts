import { createHash, timingSafeEqual } from 'node:crypto';

/**
 * Whether a presented key equals the expected secret, in time that does not
 * depend on where they differ. Hashing first gives equal lengths, which
 * `timingSafeEqual` requires, without leaking the secret's length.
 */
export function sameSecret(given: string, expected: string): boolean {
  const digest = (value: string) => createHash('sha256').update(value).digest();
  return timingSafeEqual(digest(given), digest(expected));
}
