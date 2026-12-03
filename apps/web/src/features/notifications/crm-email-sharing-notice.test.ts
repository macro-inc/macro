import { mapGraphqlNotification } from '@queries/notification/graphql/map-notification';
import { describe, expect, it } from 'vitest';
import {
  getNotificationAction,
  getNotificationContent,
  getNotificationTargetName,
  shouldShowNotificationTarget,
} from './notification-metadata';

const TEAM = '019a0000-0000-7000-8000-0000000000aa';

const mapped = (reason: string) =>
  mapGraphqlNotification({
    __typename: 'GraphqlNotification',
    id: '019a0000-0000-7000-8000-0000000000ab',
    eventType: 'crm_email_sharing_changed',
    metadata: {
      __typename: 'GraphqlCrmEmailSharingChangedMetadata',
      crmEmailSharingChangedTeamId: TEAM,
      crmEmailSharingChangedReason: reason,
    },
    entityId: TEAM,
    targetEntityType: 'TEAM',
    sent: true,
    state: { __typename: 'GraphqlNotificationState', done: false, seen: false },
    createdAt: '2026-11-25T00:00:00Z',
    viewedAt: null,
    updatedAt: '2026-11-25T00:00:00Z',
    senderId: null,
  } as unknown as Parameters<typeof mapGraphqlNotification>[0]);

const notice = mapped('COMPANIES_MERGED');

describe('CRM email sharing notice', () => {
  it('reads the notice from GraphQL with only its team and reason', () => {
    expect(notice.notification_metadata).toEqual({
      tag: 'crm_email_sharing_changed',
      content: { teamId: TEAM, reason: 'companies_merged' },
    });
    expect(notice.sender_id).toBeUndefined();
  });

  it('says the rules changed without naming companies, counts or who did it', () => {
    const unified = notice as unknown as Parameters<
      typeof getNotificationAction
    >[0];
    expect(getNotificationAction(unified)).toBe('changed');
    expect(getNotificationTargetName(unified)).toBeUndefined();
    expect(shouldShowNotificationTarget(unified)).toBe(false);
    expect(getNotificationContent(unified)).toBe(
      'Companies your sharing rules named were merged, so your rules were updated.'
    );
  });

  it('says people were merged after a merge of people, naming none of them', () => {
    const people = mapped('CONTACTS_MERGED');
    expect(people.notification_metadata).toEqual({
      tag: 'crm_email_sharing_changed',
      content: { teamId: TEAM, reason: 'contacts_merged' },
    });
    const unified = people as unknown as Parameters<
      typeof getNotificationContent
    >[0];
    expect(getNotificationTargetName(unified)).toBeUndefined();
    expect(getNotificationContent(unified)).toBe(
      'People your sharing rules named were merged, so your rules were updated.'
    );
  });

  it('tells the owner an admin stopped their sharing, naming nobody', () => {
    const stopped = mapped('STOPPED_BY_ADMIN');
    expect(stopped.notification_metadata).toEqual({
      tag: 'crm_email_sharing_changed',
      content: { teamId: TEAM, reason: 'stopped_by_admin' },
    });
    const unified = stopped as unknown as Parameters<
      typeof getNotificationContent
    >[0];
    expect(getNotificationTargetName(unified)).toBeUndefined();
    expect(getNotificationContent(unified)).toBe(
      'A team admin stopped sharing your email with CRM. You can share it again in CRM settings.'
    );
  });

  it('says the rules changed for a reason a later service sends over REST', () => {
    const later = {
      ...notice,
      notification_metadata: {
        tag: 'crm_email_sharing_changed',
        content: { teamId: TEAM, reason: 'records_split' },
      },
    } as unknown as Parameters<typeof getNotificationContent>[0];
    expect(getNotificationContent(later)).toBe(
      'Companies your sharing rules named were merged, so your rules were updated.'
    );
  });
});
