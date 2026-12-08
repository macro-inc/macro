import { t } from '@app/lib/i18n';
import { tryMacroId } from '@core/user/macroId';
import { shownEmail } from '@core/user/shown-email';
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

export type ResolveMemberEmail = (memberId: string) => string | undefined;

export function joinedMemberName(
  content: TeamMemberJoinedContent,
  resolveMemberEmail?: ResolveMemberEmail
) {
  const memberName = content.memberName?.trim();
  if (memberName) return memberName;
  const id = tryMacroId(content.memberId);
  return (
    (id && (shownEmail(id) ?? resolveMemberEmail?.(id))) ||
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
