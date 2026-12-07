import { CombinedError } from '@urql/core';
import { isAdmittedEnqueueUncertainError } from '../protocol';

/** Expected cancellation when a page releases its cache transport for navigation. */
export class CacheNavigationError extends Error {
  constructor() {
    super('cache worker host was disposed for page navigation');
    this.name = 'CacheNavigationError';
  }
}

/** Navigation itself, or an admitted enqueue it left uncertain: the enqueue
 * keeps its uncertainty code so nobody retries it, and navigation as its cause. */
const isNavigationCause = (error: unknown): boolean =>
  error instanceof CacheNavigationError ||
  (isAdmittedEnqueueUncertainError(error) &&
    error.cause instanceof CacheNavigationError);

/**
 * Whether a failure is only a page navigating away from its cache work, also
 * as the network error of a urql result. That is expected and not worth
 * reporting; every other failure, a host disposed while it still served
 * included, is.
 */
export function isCacheNavigationCancellation(error: unknown): boolean {
  if (isNavigationCause(error)) return true;
  return (
    error instanceof CombinedError &&
    error.graphQLErrors.length === 0 &&
    isNavigationCause(error.networkError)
  );
}
