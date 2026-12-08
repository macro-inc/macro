import type { ResultError } from '@core/util/result';

export const ROUTINE_CASCADE_ERROR = 'ROUTINE_CASCADE' as const;

/**
 * A launch refused because starting the run would close a loop of routines
 * or pass a chain's limit. `message` is the server's English explanation;
 * `reason` (cycle, depth, fan_out, cascade_size, or a newer server's) and
 * `path` (the chain's routine ids) let the client word its own.
 */
export type RoutineCascadeError = ResultError<typeof ROUTINE_CASCADE_ERROR> & {
  reason: string;
  path: string[];
};

function isIdList(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((id) => typeof id === 'string');
}

export function isRoutineCascadeError(
  error: unknown
): error is RoutineCascadeError {
  return (
    typeof error === 'object' &&
    error !== null &&
    'code' in error &&
    error.code === ROUTINE_CASCADE_ERROR &&
    'reason' in error &&
    typeof error.reason === 'string' &&
    'path' in error &&
    isIdList(error.path) &&
    'message' in error &&
    typeof error.message === 'string'
  );
}

/**
 * Only the scheduler's chain refusal: a JSON 409 with a cascade code. A
 * plain-text 409 (already running) is not one.
 */
export async function readRoutineCascadeError(
  response: Response
): Promise<RoutineCascadeError | undefined> {
  if (response.status !== 409) return;
  try {
    const body: unknown = await response.clone().json();
    if (
      typeof body === 'object' &&
      body !== null &&
      'code' in body &&
      (body.code === 'cascade_cycle' || body.code === 'cascade_limit') &&
      'reason' in body &&
      typeof body.reason === 'string' &&
      'error' in body &&
      typeof body.error === 'string'
    ) {
      return {
        code: ROUTINE_CASCADE_ERROR,
        reason: body.reason,
        path: 'path' in body && isIdList(body.path) ? body.path : [],
        message: body.error,
      };
    }
  } catch {
    // A plain-text 409 is a conflict, not a chain refusal.
  }
}
