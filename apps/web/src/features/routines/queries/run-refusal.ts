import { formatLocale, t } from '@app/lib/i18n';
import { ThrownResultError } from '@core/util/result';
import { RoutineAppsCode } from '@service-scheduled-action/generated/schemas/routineAppsCode';
import {
  isRoutineAppsError,
  type RoutineAppsError,
} from '@service-scheduled-action/routine-apps';
import {
  isRoutineCascadeError,
  type RoutineCascadeError,
} from '@service-scheduled-action/routine-cascade';
import { match } from 'ts-pattern';

/**
 * Why the scheduler refused to start a run, in the interface language: over
 * its routine's apps, naming them, or because it would loop or pass a chain
 * of routines' limit. Undefined for any other failure, and for an apps
 * refusal that names no app, whose own message says what to do.
 */
export function runRefusalMessage(error: unknown): string | undefined {
  const cascade = routineCascadeRefusal(error);
  if (cascade) return cascadeRefusalMessage(cascade);
  const refusal = routineAppsRefusal(error);
  if (!refusal || refusal.apps.length === 0) return;
  const reason = refusal.reason;
  if (!isRoutineAppsCode(reason)) return refusal.message;
  const params = {
    apps: new Intl.ListFormat(formatLocale(), { type: 'conjunction' }).format(
      refusal.apps
    ),
    count: refusal.apps.length,
  };
  return match(reason)
    .with(RoutineAppsCode.apps_not_connected, () =>
      t('routineMenu.appsNotConnected', params)
    )
    .with(RoutineAppsCode.apps_unsupported, () =>
      t('routineMenu.appsUnsupported', params)
    )
    .exhaustive(() => refusal.message);
}

/** The scheduler's refusal of a run over its routine's apps, if `error` is one. */
export function routineAppsRefusal(
  error: unknown
): RoutineAppsError | undefined {
  if (!(error instanceof ThrownResultError)) return;
  return error.errors.find(isRoutineAppsError);
}

function isRoutineAppsCode(value: string): value is RoutineAppsCode {
  return Object.values(RoutineAppsCode).some((code) => code === value);
}

/** The scheduler's refusal of a run that would loop or pass a chain's limit. */
export function routineCascadeRefusal(
  error: unknown
): RoutineCascadeError | undefined {
  if (!(error instanceof ThrownResultError)) return;
  return error.errors.find(isRoutineCascadeError);
}

/** A newer server's reason this client doesn't know keeps its own message. */
function cascadeRefusalMessage(refusal: RoutineCascadeError): string {
  return match(refusal.reason)
    .with('cycle', () => t('routineMenu.cascadeCycle'))
    .with('depth', () => t('routineMenu.cascadeDepth'))
    .with('fan_out', () => t('routineMenu.cascadeFanOut'))
    .with('cascade_size', () => t('routineMenu.cascadeSize'))
    .otherwise(() => refusal.message);
}
