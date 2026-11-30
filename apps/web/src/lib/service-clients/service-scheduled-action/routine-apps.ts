import type { ResultError } from '@core/util/result';
import { RoutineAppsCode } from './generated/schemas';

export const ROUTINE_APPS_ERROR = 'ROUTINE_APPS' as const;

/**
 * A run refused over the apps its routine requires: the owner hasn't
 * connected them all, or the routine's agent can't use apps. `message` is the
 * server's English explanation; `apps` names the routine's apps for a
 * translated one.
 */
export type RoutineAppsError = ResultError<typeof ROUTINE_APPS_ERROR> & {
  reason: RoutineAppsCode;
  apps: string[];
};

function isRoutineAppsCode(value: unknown): value is RoutineAppsCode {
  return Object.values(RoutineAppsCode).some((code) => code === value);
}

function isAppList(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((app) => typeof app === 'string');
}

export function isRoutineAppsError(error: unknown): error is RoutineAppsError {
  return (
    typeof error === 'object' &&
    error !== null &&
    'code' in error &&
    error.code === ROUTINE_APPS_ERROR &&
    'reason' in error &&
    isRoutineAppsCode(error.reason) &&
    'apps' in error &&
    isAppList(error.apps) &&
    'message' in error &&
    typeof error.message === 'string'
  );
}

/** Only the scheduler's app refusal; other 422s are unrelated. */
export async function readRoutineAppsError(
  response: Response
): Promise<RoutineAppsError | undefined> {
  if (response.status !== 422) return;
  try {
    const body: unknown = await response.clone().json();
    if (
      typeof body === 'object' &&
      body !== null &&
      'code' in body &&
      isRoutineAppsCode(body.code) &&
      'apps' in body &&
      isAppList(body.apps) &&
      'error' in body &&
      typeof body.error === 'string'
    ) {
      return {
        code: ROUTINE_APPS_ERROR,
        reason: body.code,
        apps: body.apps,
        message: body.error,
      };
    }
  } catch {
    // A plain-text or malformed 422 is not an app refusal.
  }
}
