/**
 * What a seal is bound to (`context/seals.ts`): the thing an origin is
 * attached to, so a seal holds for nothing else.
 */
import { createHash } from 'node:crypto';

const digest = (text: string): string =>
  createHash('sha256').update(text).digest('hex');

/** What a job's seal is bound to: the job, and its request as written. */
export const jobBound = (jobId: string, request: string): string =>
  `job:${jobId}:${digest(request)}`;

/**
 * What a schedule's seal is bound to: its name, and what it does when it
 * fires (the request it wakes with, and the file it waits for), so the same
 * name set to do something else carries nobody's weight.
 */
export const scheduleBound = (
  name: string,
  act: { readonly wake?: string; readonly ifFile?: string }
): string =>
  `schedule:${name}:${digest(JSON.stringify([act.wake ?? '', act.ifFile ?? '']))}`;
