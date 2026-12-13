import { t } from '@app/lib/i18n';
import { ThrownResultError } from '@core/util/result';
import { recordCreationRefusal } from './record-creation-refusal';

/** Why a person wasn't created, in words for the dialog that tried. */
export function contactCreationError(cause: unknown, admin: boolean): string {
  const refusal = recordCreationRefusal(cause);
  if (refusal) return refusal;
  if (cause instanceof ThrownResultError) {
    // Only admins and owners restore, and no other admin sees a member's
    // private company, so a member is not told to restore it.
    if (cause.errors.some((e) => e.code === 'COMPANY_ARCHIVED')) {
      return admin
        ? t('crm.contactCompanyArchivedRestore')
        : t('crm.contactCompanyArchived');
    }
    if (cause.errors.some((e) => e.code === 'CONFLICT')) {
      return t('crm.contactExists');
    }
    if (cause.errors.some((e) => e.code === 'FORBIDDEN')) {
      return t('crm.crmNotEnabled');
    }
    if (cause.errors.some((e) => e.code === 'BAD_REQUEST')) {
      return t('crm.checkDetails');
    }
  }
  return t('crm.contactCreateFailed');
}
