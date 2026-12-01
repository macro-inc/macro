import type { ResultError } from '@core/util/result';
import type { TooManyPendingLinksResponse } from './generated/schemas/tooManyPendingLinksResponse';

/**
 * A Gmail or Outlook connect the auth service refused (429) because the user
 * already has as many connect attempts pending as they may, with when a new
 * connect can start; `retryAt` is undefined when the body did not say.
 */
export type TooManyPendingLinksError = ResultError<'TOO_MANY_PENDING_LINKS'> & {
  retryAt: Date | undefined;
};

function isRefusalBody(body: unknown): body is TooManyPendingLinksResponse {
  return (
    typeof body === 'object' &&
    body !== null &&
    'retry_at' in body &&
    typeof body.retry_at === 'string'
  );
}

async function retryAt(response: Response): Promise<Date | undefined> {
  const body: unknown = await response
    .clone()
    .json()
    .catch(() => undefined);
  if (!isRefusalBody(body)) return undefined;
  const date = new Date(body.retry_at);
  return Number.isNaN(date.getTime()) ? undefined : date;
}

/** Reads the 429 both inbox connect routes answer with. */
export async function readTooManyPendingLinks(
  response: Response
): Promise<TooManyPendingLinksError> {
  return {
    code: 'TOO_MANY_PENDING_LINKS',
    message: 'Too many pending inbox connections',
    retryAt: await retryAt(response),
  };
}

/**
 * The pending-links refusal among a connect's errors, if it is one, with
 * when a new connect can start when the refusal said.
 */
export function findTooManyPendingLinks(
  errors: ReadonlyArray<{ code: string }>
): { retryAt: Date | undefined } | undefined {
  const refusal = errors.find(
    (error) => error.code === 'TOO_MANY_PENDING_LINKS'
  );
  if (!refusal) return undefined;
  const retryAt =
    'retryAt' in refusal && refusal.retryAt instanceof Date
      ? refusal.retryAt
      : undefined;
  return { retryAt };
}
