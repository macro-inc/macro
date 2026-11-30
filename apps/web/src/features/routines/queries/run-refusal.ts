import { formatLocale, t } from '@app/lib/i18n';
import { ThrownResultError } from '@core/util/result';
import { RoutineAppsCode } from '@service-scheduled-action/generated/schemas';
import { isRoutineAppsError } from '@service-scheduled-action/routine-apps';
import { match } from 'ts-pattern';

/**
 * Why the scheduler refused to start a run over its routine's apps, naming
 * them, in the interface language. Undefined for any other failure, and for
 * a refusal that names no app, whose own message says what to do.
 */
export function runRefusalMessage(error: unknown): string | undefined {
  if (!(error instanceof ThrownResultError)) return;
  const refusal = error.errors.find(isRoutineAppsError);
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

function isRoutineAppsCode(value: string): value is RoutineAppsCode {
  return Object.values(RoutineAppsCode).some((code) => code === value);
}
