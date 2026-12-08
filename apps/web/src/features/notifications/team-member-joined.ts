import { t } from '@app/lib/i18n';
import { getShownEmailFor } from '@core/user';
import { match } from 'ts-pattern';
import type { UnifiedNotification } from './types';

type TeamMemberJoinedContent = Extract<
  UnifiedNotification['notification_metadata'],
  { tag: 'team_member_joined' }
>['content'];

export function joinedTeamId(notification: UnifiedNotification) {
  const metadata = notification.notification_metadata;
  if (
    metadata.tag === 'team_member_joined' &&
    notification.notification_event_type === 'team_member_joined' &&
    notification.entity_type === 'team' &&
    notification.entity_id === metadata.content.teamId
  ) {
    return metadata.content.teamId;
  }
}

export function joinedMemberName(content: TeamMemberJoinedContent) {
  return (
    content.memberName?.trim() ||
    getShownEmailFor(content.memberId) ||
    t('notificationsInbox.unknownTeamMember')
  );
}

export function teamJoinMethod(content: TeamMemberJoinedContent) {
  return match(content.joinMethod)
    .with('inviteAccepted', () => t('notificationsInbox.joinedByInvitation'))
    .with('domainAutoJoin', () => t('notificationsInbox.joinedByDomain'))
    .with('inviteLink', () => t('notificationsInbox.joinedByInviteLink'))
    .with('teamAgent', () => t('notificationsInbox.joinedAsTeamAgent'))
    .exhaustive(() => undefined);
}
