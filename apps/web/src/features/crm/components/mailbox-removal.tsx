import { formatLocale, t } from '@app/lib/i18n';
import { ConfirmDialog } from '@ui';
import { Show } from 'solid-js';
import type { RestoreDone } from '../core/mailbox-removal';

/** "3 companies and 12 people", leaving out a kind there are none of. */
export function removalRecords(companies: number, contacts: number) {
  const companyText = t('crm.removalCompanies', { count: companies });
  const peopleText = t('crm.removalPeople', { count: contacts });
  if (contacts === 0) return companyText;
  if (companies === 0) return peopleText;
  return t('crm.removalCompaniesAndPeople', {
    companies: companyText,
    people: peopleText,
  });
}

export function trashDate(value: string) {
  return new Intl.DateTimeFormat(formatLocale(), {
    dateStyle: 'medium',
  }).format(new Date(value));
}

export function restoreMessage(done: RestoreDone) {
  if (!done.counted) return t('crm.trashRestoredUncounted');
  const restored = done.restoredCompanies + done.restoredContacts;
  const skipped = done.skippedCompanies + done.skippedContacts;
  const parts = [
    restored > 0
      ? t('crm.trashRestored', {
          records: removalRecords(
            done.restoredCompanies,
            done.restoredContacts
          ),
        })
      : undefined,
    skipped > 0
      ? t('crm.trashSkipped', {
          records: removalRecords(done.skippedCompanies, done.skippedContacts),
        })
      : undefined,
  ].filter((part) => part !== undefined);
  return parts.length > 0 ? parts.join(' ') : t('crm.trashRestoredUncounted');
}

/**
 * Asks before removing what only one mailbox added. `own` follows the
 * owner's stop and offers Keep; `admin` names the mailbox, and says when
 * removing also stops it sharing. Either says when archived companies go.
 */
export function RemovalConfirmDialog(props: {
  audience: 'own' | 'admin';
  open: boolean;
  pending: boolean;
  mailbox: string;
  companies: number;
  contacts: number;
  /** Archived companies among them, which removing lets mail add again. */
  archivedCompanies: number;
  /** The mailbox still shares, so removing stops it. */
  sharing: boolean;
  /** The counts changed since they were first shown. */
  changed: boolean;
  /** The last Remove went unanswered. */
  unconfirmed: boolean;
  onConfirm: () => void;
  onDismiss: () => void;
}) {
  const records = () => removalRecords(props.companies, props.contacts);
  const title = () =>
    props.audience === 'own'
      ? t('crm.removalOwnTitle', { records: records() })
      : t('crm.removalAdminTitle', {
          records: records(),
          mailbox: props.mailbox,
        });
  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={(open) => !open && props.onDismiss()}
      title={title()}
      tone="danger"
      confirmLabel={t('crm.removalRemove')}
      cancelLabel={
        props.audience === 'own' ? t('crm.removalKeep') : t('crm.cancel')
      }
      pending={props.pending}
      onConfirm={props.onConfirm}
      body={
        <div class="flex flex-col gap-2">
          <Show when={props.changed}>
            <p role="status">{t('crm.removalChanged')}</p>
          </Show>
          <p>
            <Show when={props.audience === 'admin' && props.sharing}>
              {t('crm.removalStopsSharing')}{' '}
            </Show>
            {props.audience === 'own'
              ? t('crm.removalOwnBody')
              : t('crm.removalAdminBody')}
          </p>
          <Show when={props.archivedCompanies > 0}>
            <p>
              {t('crm.removalArchivedCompanies', {
                count: props.archivedCompanies,
              })}
            </p>
          </Show>
          <Show when={props.unconfirmed}>
            <p role="alert" class="text-failure">
              {t('crm.removalUnconfirmed')}
            </p>
          </Show>
        </div>
      }
    />
  );
}
