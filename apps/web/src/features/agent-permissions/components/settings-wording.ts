import { t } from '@app/lib/i18n';
import { thrownResultErrorHasCode } from '@core/util/result';
import { match } from 'ts-pattern';
import type { PermissionKind, PermissionState } from '../core/model';

/** An action row's name: Read, Write, Send, Delete. */
export function kindLabel(kind: PermissionKind): string {
  return match(kind)
    .with('read', () => t('agentPermissions.kindRead'))
    .with('write', () => t('agentPermissions.kindWrite'))
    .with('send', () => t('agentPermissions.kindSend'))
    .with('delete', () => t('agentPermissions.kindDelete'))
    .exhaustive();
}

export function stateLabel(state: PermissionState): string {
  return match(state)
    .with('allow', () => t('agentPermissions.stateAllow'))
    .with('ask', () => t('agentPermissions.stateAsk'))
    .with('deny', () => t('agentPermissions.stateDeny'))
    .exhaustive();
}

/** A failed policy save, in words: the API's refusal when it gave one. */
export function saveErrorMessage(error: unknown): string {
  if (thrownResultErrorHasCode(error, 'needs_person')) {
    return t('agentPermissions.needsPerson');
  }
  if (thrownResultErrorHasCode(error, 'unknown_target')) {
    return t('agentPermissions.unknownTarget');
  }
  return t('agentPermissions.saveFailed');
}
