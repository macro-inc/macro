import { formatLocale, t } from '@app/lib/i18n';
import { AccountManagerScope } from '@service-storage/generated/schemas/accountManagerScope';
import { match } from 'ts-pattern';

/** Every scope a grant can hold, in the order the server stores them. */
export const ACCOUNT_MANAGER_SCOPES: readonly AccountManagerScope[] =
  Object.values(AccountManagerScope);

/** What a request asks for when it names no scopes: everything but sending mail. */
export const DEFAULT_REQUEST_SCOPES: readonly AccountManagerScope[] =
  ACCOUNT_MANAGER_SCOPES.filter(
    (scope) => scope !== AccountManagerScope.mail_send
  );

export function scopeLabel(scope: AccountManagerScope): string {
  return match(scope)
    .with('mail_read', () => t('accountManager.scopeMailRead'))
    .with('mail_send', () => t('accountManager.scopeMailSend'))
    .with('documents', () => t('accountManager.scopeDocuments'))
    .with('tasks', () => t('accountManager.scopeTasks'))
    .with('channels', () => t('accountManager.scopeChannels'))
    .with('calendar', () => t('accountManager.scopeCalendar'))
    .with('databases', () => t('accountManager.scopeDatabases'))
    .exhaustive();
}

export function scopeDescription(scope: AccountManagerScope): string {
  return match(scope)
    .with('mail_read', () => t('accountManager.scopeMailReadDetail'))
    .with('mail_send', () => t('accountManager.scopeMailSendDetail'))
    .with('documents', () => t('accountManager.scopeDocumentsDetail'))
    .with('tasks', () => t('accountManager.scopeTasksDetail'))
    .with('channels', () => t('accountManager.scopeChannelsDetail'))
    .with('calendar', () => t('accountManager.scopeCalendarDetail'))
    .with('databases', () => t('accountManager.scopeDatabasesDetail'))
    .exhaustive();
}

/** A grant's scopes as one list in the viewer's language, in stored order. */
export function scopeSummary(scopes: readonly AccountManagerScope[]): string {
  const ordered = ACCOUNT_MANAGER_SCOPES.filter((scope) =>
    scopes.includes(scope)
  );
  return new Intl.ListFormat(formatLocale(), { type: 'conjunction' }).format(
    ordered.map(scopeLabel)
  );
}
