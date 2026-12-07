import type { WithNotification } from '@entity/types/notification';
import { newestRowNotification } from './row-notification';
import type { UnifiedNotification } from './types';

/**
 * The Discussion message a notification on a company or contact names, done
 * or not.
 */
export function crmDiscussionMessageId(
  notification: UnifiedNotification | undefined
): string | undefined {
  const metadata = notification?.notification_metadata;
  return metadata?.tag === 'crm_discussion'
    ? metadata.content.messageId
    : undefined;
}

/**
 * The Discussion message a company or contact row opens at: the one its newest
 * outstanding notification names, when that notification is about the
 * record's Discussion. Reading it does not dismiss it.
 */
export function getCrmDiscussionMessage(
  entity: WithNotification<{ type: string }>
): string | undefined {
  if (entity.type !== 'crm_contact' && entity.type !== 'crm_company') return;
  return crmDiscussionMessageId(newestRowNotification(entity));
}
