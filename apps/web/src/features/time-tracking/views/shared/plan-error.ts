import { t } from '@app/lib/i18n';
import type { TimeWriteError } from '../../queries/write-result';

/** Why a plan did not land, as the place it was typed says it. */
export function planErrorText(error: TimeWriteError): string {
  return error.kind === 'refused' && error.code === 'FORBIDDEN'
    ? t('timeTracking.planNotAllowed')
    : t('timeTracking.planFailed');
}
