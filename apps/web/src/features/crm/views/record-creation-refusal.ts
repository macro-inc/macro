import { t } from '@app/lib/i18n';
import { ThrownResultError } from '@core/util/result';
import { match } from 'ts-pattern';
import { privacyRefusalMessage } from '../primitives/record-privacy';

/**
 * Why a new record's visibility, details or phone numbers were refused, in
 * the words the record's own controls use; undefined for any other failure.
 */
export function recordCreationRefusal(cause: unknown): string | undefined {
  if (!(cause instanceof ThrownResultError)) return undefined;
  for (const { code } of cause.errors) {
    const message = match(code)
      .returnType<string | undefined>()
      .with('inherited', 'shared_with_others', 'no_ownership_evidence', (r) =>
        privacyRefusalMessage(r)
      )
      .with('PRIVATE_RECORDS_UNAVAILABLE', () =>
        t('crmRecord.privacyUnavailable')
      )
      .with('PRIVATE_RECORDS_AVAILABILITY_UNKNOWN', () =>
        t('crmRecord.privacyUnchecked')
      )
      .with('CONTACT_PHONES_UNAVAILABLE', () => t('crm.phonesUnavailable'))
      .with('CONTACT_PHONES_AVAILABILITY_UNKNOWN', () =>
        t('crm.phonesUnchecked')
      )
      .with('CRM_BUSY', () => t('crm.createBusy'))
      .with('CREATE_VISIBILITY_UNSUPPORTED', () =>
        t('crm.createJustMeUnsupported')
      )
      .with('CREATE_DETAILS_UNSUPPORTED', () =>
        t('crm.createDetailsUnsupported')
      )
      .with('CREATE_JUST_ME_AND_DETAILS_UNSUPPORTED', () =>
        t('crm.createJustMeAndDetailsUnsupported')
      )
      .otherwise(() => undefined);
    if (message) return message;
  }
  return undefined;
}
