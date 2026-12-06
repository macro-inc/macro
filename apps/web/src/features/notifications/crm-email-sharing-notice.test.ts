import { mapGraphqlNotification } from '@queries/notification/graphql/map-notification';
import type { GraphqlCrmEmailSharingChangeReason } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it } from 'vitest';
import {
  getNotificationAction,
  getNotificationContent,
  getNotificationTargetName,
  shouldShowNotificationTarget,
} from './notification-metadata';
import type { UnifiedNotification } from './types';

const TEAM = '019a0000-0000-7000-8000-0000000000aa';

const mapped = (
  reason: GraphqlCrmEmailSharingChangeReason,
  trashed: { companies?: number | null; contacts?: number | null } = {}
) =>
  mapGraphqlNotification({
    __typename: 'GraphqlNotification',
    id: '019a0000-0000-7000-8000-0000000000ab',
    eventType: 'crm_email_sharing_changed',
    metadata: {
      __typename: 'GraphqlCrmEmailSharingChangedMetadata',
      crmEmailSharingChangedTeamId: TEAM,
      crmEmailSharingChangedReason: reason,
      crmEmailSharingChangedTrashedCompanies: trashed.companies ?? null,
      crmEmailSharingChangedTrashedContacts: trashed.contacts ?? null,
    },
    entityId: TEAM,
    entityType: 'TEAM',
    targetEntityType: 'TEAM',
    sent: true,
    state: 'UNSEEN',
    createdAt: '2026-11-25T00:00:00Z',
    viewedAt: null,
    updatedAt: '2026-11-25T00:00:00Z',
    senderId: null,
  });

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
    const unified = notice;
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
    const unified = people;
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
    const unified = stopped;
    expect(getNotificationTargetName(unified)).toBeUndefined();
    expect(getNotificationContent(unified)).toBe(
      'A team admin stopped sharing your email with CRM. You can share it again in CRM settings.'
    );
  });

  it('says what an admin moved to the Trash when they stopped the sharing', () => {
    const body = (trashedCompanies: number, trashedContacts: number) =>
      getNotificationContent({
        ...notice,
        notification_metadata: {
          tag: 'crm_email_sharing_changed',
          content: {
            teamId: TEAM,
            reason: 'stopped_by_admin',
            trashedCompanies,
            trashedContacts,
          },
        },
      });
    expect(body(2, 5)).toBe(
      'A team admin stopped sharing your email with CRM and moved the 2 companies and 5 people only your mailbox added to the Trash, where admins can restore them. You can share it again in CRM settings.'
    );
    expect(body(1, 0)).toContain(' moved the 1 company only your mailbox ');
    expect(body(0, 1)).toContain(' moved the 1 person only your mailbox ');
    expect(body(0, 0)).toBe(getNotificationContent(mapped('STOPPED_BY_ADMIN')));
  });

  it('reads what an admin moved to the Trash from GraphQL', () => {
    const trashed = mapped('STOPPED_BY_ADMIN', { companies: 1, contacts: 2 });
    expect(trashed.notification_metadata).toEqual({
      tag: 'crm_email_sharing_changed',
      content: {
        teamId: TEAM,
        reason: 'stopped_by_admin',
        trashedCompanies: 1,
        trashedContacts: 2,
      },
    });
    expect(getNotificationContent(trashed)).toBe(
      'A team admin stopped sharing your email with CRM and moved the 1 company and 2 people only your mailbox added to the Trash, where admins can restore them. You can share it again in CRM settings.'
    );
    // A stop sent before counts existed carries none.
    expect(
      getNotificationContent(
        mapped('STOPPED_BY_ADMIN', { companies: null, contacts: null })
      )
    ).toBe(getNotificationContent(mapped('STOPPED_BY_ADMIN')));
  });

  it('says the rules changed for a reason a later service sends over REST', () => {
    const later: UnifiedNotification = {
      ...notice,
      notification_metadata: {
        tag: 'crm_email_sharing_changed',
        content: { teamId: TEAM, reason: 'records_split' as string },
      } as UnifiedNotification['notification_metadata'],
    };
    expect(getNotificationContent(later)).toBe(getNotificationContent(notice));
  });
});
