/**
 * Macro's own dialogs for what a page asks: consent, opening a link, and
 * requesting access. The page only proposes; the person decides here.
 * Connecting an app and confirming a write to one are in
 * `components/app-dialogs.tsx`.
 */

import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { accessRequestsClient } from '@service-storage/access-requests';
import type { ShareEntityType } from '@service-storage/generated/schemas/shareEntityType';
import { confirmDialog } from '@ui';
import type { RefusalCode, RefusedEntity } from './bridge';

/** The word for an item's kind, as refusals say it. */
export function entityLabel(type: string | undefined): string {
  switch (type) {
    case 'document':
      return t('artifacts.entityDocument');
    case 'project':
      return t('artifacts.entityProject');
    case 'chat':
      return t('artifacts.entityChat');
    case 'database':
      return t('artifacts.entityDatabase');
    case 'initiative':
      return t('artifacts.entityInitiative');
    default:
      return t('artifacts.entityItem');
  }
}

/** The words for each refusal, read when shown so they follow the language. */
const REFUSAL_TEXT: Record<RefusalCode, (entity?: RefusedEntity) => string> = {
  consent_required: () => t('artifacts.refusalConsentRequired'),
  gesture_required: () => t('artifacts.refusalGestureRequired'),
  read_only: () => t('artifacts.refusalReadOnly'),
  no_access: (entity) =>
    t('artifacts.refusalNoAccess', { type: entityLabel(entity?.type) }),
  rate_limited: () => t('artifacts.refusalRateLimited'),
  not_allowed: () => t('artifacts.refusalNotAllowed'),
  sign_in_required: () => t('artifacts.refusalSignInRequired'),
  waiting_for_approval: () => t('artifacts.refusalWaitingForApproval'),
  not_shared: () => t('artifacts.refusalNotShared'),
  not_declared: () => t('artifacts.refusalNotDeclared'),
  paused: () => t('artifacts.refusalPaused'),
  routine_changed: () => t('artifacts.refusalRoutineChanged'),
  routine_unavailable: () => t('artifacts.refusalRoutineUnavailable'),
  allowance_exhausted: () => t('artifacts.refusalAllowanceExhausted'),
  apps_not_connected: () => t('artifacts.refusalAppsNotConnected'),
  app_not_declared: () => t('artifacts.refusalAppNotDeclared'),
  app_not_connected: () => t('artifacts.refusalAppNotConnected'),
  cancelled: () => t('artifacts.refusalCancelled'),
  unavailable: () => t('artifacts.refusalUnavailable'),
};

/** The words for a refusal, for the page to show. */
export function describeRefusal(
  code: RefusalCode,
  entity?: RefusedEntity
): string {
  return REFUSAL_TEXT[code](entity);
}

/**
 * A connected app's name from its slug, as people know it: `google_sheets`
 * is Google Sheets.
 */
export function appName(slug: string): string {
  return slug
    .split('_')
    .filter((word) => word !== '')
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(' ');
}

/** `apps` by name, joined as a list in the viewer's language. */
function appList(apps: readonly string[]): string {
  return new Intl.ListFormat(formatLocale(), { type: 'conjunction' }).format(
    apps.map(appName)
  );
}

/**
 * The consent question, with the design's exact words, naming the connected
 * apps the page uses. `adding` asks only about apps a new version uses.
 */
export async function confirmConsent(
  apps: readonly string[],
  adding: boolean
): Promise<boolean> {
  const names = appList(apps);
  if (adding) {
    return await confirmDialog({
      title: t('artifacts.consentAppsTitle', { apps: names }),
      body: t('artifacts.consentAppsBody', { apps: names }),
      confirmLabel: t('artifacts.consentAllow'),
      cancelLabel: t('artifacts.consentNotNow'),
    });
  }
  const body =
    apps.length === 0
      ? t('artifacts.consentBody')
      : `${t('artifacts.consentBody')} ${t('artifacts.consentApps', { apps: names })}`;
  return await confirmDialog({
    title: t('artifacts.consentTitle'),
    body,
    confirmLabel: t('artifacts.consentAllow'),
    cancelLabel: t('artifacts.consentNotNow'),
  });
}

/** Show where a link goes before opening it. */
export async function confirmOpenUrl(url: string): Promise<boolean> {
  return await confirmDialog({
    title: t('artifacts.openUrlTitle'),
    body: `${t('artifacts.openUrlBody')} ${url}`,
    confirmLabel: t('artifacts.openUrlConfirm'),
    cancelLabel: t('artifacts.openUrlCancel'),
  });
}

/** Open a link the person confirmed, with nothing of the app attached. */
export function openConfirmedUrl(url: string): void {
  window.open(url, '_blank', 'noopener,noreferrer');
}

/** Ask to request access to `entity`, and send the request on yes. */
export async function requestEntityAccess(
  entity: RefusedEntity
): Promise<boolean> {
  const confirmed = await confirmDialog({
    title: t('artifacts.requestAccessTitle'),
    body: t('artifacts.requestAccessBody', { type: entityLabel(entity.type) }),
    confirmLabel: t('artifacts.requestAccessConfirm'),
    cancelLabel: t('artifacts.requestAccessCancel'),
  });
  if (!confirmed) return false;
  const sent = await accessRequestsClient.submit(
    { entityType: entity.type as ShareEntityType, entityId: entity.id },
    'view'
  );
  if (sent.isErr()) {
    toast.failure(t('artifacts.requestAccessFailed'));
    return false;
  }
  toast.success(t('artifacts.requestAccessSent'));
  return true;
}
