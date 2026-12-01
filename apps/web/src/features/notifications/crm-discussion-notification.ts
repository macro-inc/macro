import type { WithNotification } from '@entity/types/notification';
import { newestRowNotification } from './row-notification';

/**
 * The Discussion message a company or contact row opens at: the one its newest
 * outstanding notification names, when that notification is about the
 * record's Discussion. Reading it does not dismiss it.
 */
export function getCrmDiscussionMessage(
  entity: WithNotification<{ type: string }>
): string | undefined {
  if (entity.type !== 'crm_contact' && entity.type !== 'crm_company') return;
  const metadata = newestRowNotification(entity)?.notification_metadata;
  return metadata?.tag === 'crm_discussion'
    ? metadata.content.messageId
    : undefined;
}
