import { timingSafeEqual } from 'node:crypto';

/** Whether `provided` equals a configured, non-empty `expected` key, compared in constant time. */
export function keyMatches(
  expected: string | undefined,
  provided: string | undefined
): boolean {
  if (!expected || !provided) return false;

  const left = new TextEncoder().encode(expected);
  const right = new TextEncoder().encode(provided);
  return left.length === right.length && timingSafeEqual(left, right);
}
