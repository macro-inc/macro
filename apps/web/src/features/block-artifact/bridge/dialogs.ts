/**
 * Macro's own dialogs for what a page asks: consent, opening a link, and
 * requesting access. The page only proposes; the person decides here.
 */

import { t } from '@app/lib/i18n';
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

/** The words for a refusal, for the page to show. */
export function describeRefusal(
  code: RefusalCode,
  entity?: RefusedEntity
): string {
  switch (code) {
    case 'consent_required':
      return t('artifacts.refusalConsentRequired');
    case 'gesture_required':
      return t('artifacts.refusalGestureRequired');
    case 'read_only':
      return t('artifacts.refusalReadOnly');
    case 'no_access':
      return t('artifacts.refusalNoAccess', {
        type: entityLabel(entity?.type),
      });
    case 'rate_limited':
      return t('artifacts.refusalRateLimited');
    case 'not_allowed':
      return t('artifacts.refusalNotAllowed');
    case 'sign_in_required':
      return t('artifacts.refusalSignInRequired');
    case 'waiting_for_approval':
      return t('artifacts.refusalWaitingForApproval');
    case 'not_shared':
      return t('artifacts.refusalNotShared');
    case 'not_declared':
      return t('artifacts.refusalNotDeclared');
    case 'paused':
      return t('artifacts.refusalPaused');
    case 'routine_changed':
      return t('artifacts.refusalRoutineChanged');
    case 'routine_unavailable':
      return t('artifacts.refusalRoutineUnavailable');
    case 'allowance_exhausted':
      return t('artifacts.refusalAllowanceExhausted');
    case 'apps_not_connected':
      return t('artifacts.refusalAppsNotConnected');
    case 'cancelled':
      return t('artifacts.refusalCancelled');
    case 'unavailable':
      return t('artifacts.refusalUnavailable');
  }
}

/**
 * Macro's dialogs draw over the app, and a full-screen element hides
 * everything else, so a presented page leaves full screen first: the person
 * sees what they decide.
 */
async function leavePresentation(): Promise<void> {
  if (!document.fullscreenElement) return;
  try {
    await document.exitFullscreen();
  } catch {
    // The browser left full screen first.
  }
}

/** The consent question, with the design's exact words. */
export async function confirmConsent(): Promise<boolean> {
  await leavePresentation();
  return await confirmDialog({
    title: t('artifacts.consentTitle'),
    body: t('artifacts.consentBody'),
    confirmLabel: t('artifacts.consentAllow'),
    cancelLabel: t('artifacts.consentNotNow'),
  });
}

/** Show where a link goes before opening it. */
export async function confirmOpenUrl(url: string): Promise<boolean> {
  await leavePresentation();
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
  await leavePresentation();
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
