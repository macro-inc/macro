import { t } from '@app/lib/i18n';
import { removalRecords } from './core/mailbox-removal';

/**
 * The notice that a team admin stopped someone's CRM email sharing, with how
 * many companies and people the removal after it moved to the Trash. Counts
 * only: the owner may not see the records.
 */
export function emailSharingStoppedByAdminBody(
  trashedCompanies: number,
  trashedContacts: number
) {
  if (trashedCompanies + trashedContacts === 0) {
    return t('crm.emailSharingStoppedByAdminBody');
  }
  return t('crm.emailSharingStoppedByAdminTrashedBody', {
    records: removalRecords(trashedCompanies, trashedContacts),
  });
}
