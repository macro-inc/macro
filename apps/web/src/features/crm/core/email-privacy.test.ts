import { describe, expect, it } from 'vitest';
import {
  type EmailConsent,
  type EmailPrivacyMailbox,
  hasOwnSharedMailbox,
  rulesKeepSharingOff,
  type SharedInboxPrivacy,
  showMultiInboxList,
  threadMailboxSharingStatus,
  visibleSharedInboxes,
} from './email-privacy';

const mailbox = (
  overrides: Partial<EmailPrivacyMailbox> = {}
): EmailPrivacyMailbox => ({
  linkId: 'link-primary',
  emailAddress: 'member@example.com',
  isPrimary: true,
  enabled: false,
  mode: 'all',
  canEnable: true,
  ...overrides,
});

const sharedInbox = (
  overrides: Partial<SharedInboxPrivacy> = {}
): SharedInboxPrivacy => ({
  linkId: 'link-shared',
  emailAddress: 'shared@example.com',
  enabled: false,
  mode: 'all',
  isConnected: true,
  canManage: true,
  canStop: true,
  ...overrides,
});

describe('hasOwnSharedMailbox', () => {
  it('returns true when either legacy primary or any secondary mailbox shares', () => {
    expect(hasOwnSharedMailbox(undefined)).toBe(false);
    expect(
      hasOwnSharedMailbox({ enabled: false, mailboxes: [mailbox()] })
    ).toBe(false);
    expect(hasOwnSharedMailbox({ enabled: true, mailboxes: [] })).toBe(true);
    expect(
      hasOwnSharedMailbox({
        enabled: false,
        mailboxes: [
          mailbox({ isPrimary: true, enabled: false }),
          mailbox({
            linkId: 'link-secondary',
            emailAddress: 'alt@example.org',
            isPrimary: false,
            enabled: true,
          }),
        ],
      })
    ).toBe(true);
  });
});

describe('showMultiInboxList', () => {
  it('requires both client flag and server gate unless a secondary mailbox is already shared', () => {
    const primaryOnly = [mailbox({ enabled: true })];
    const withSharedSecondary = [
      mailbox({ enabled: false }),
      mailbox({
        linkId: 'link-secondary',
        emailAddress: 'alt@example.org',
        isPrimary: false,
        enabled: true,
      }),
    ];

    expect(showMultiInboxList(undefined, true)).toBe(false);
    expect(
      showMultiInboxList(
        { multiInboxAvailable: true, mailboxes: primaryOnly },
        false
      )
    ).toBe(false);
    expect(
      showMultiInboxList(
        { multiInboxAvailable: false, mailboxes: primaryOnly },
        true
      )
    ).toBe(false);
    expect(
      showMultiInboxList(
        { multiInboxAvailable: true, mailboxes: primaryOnly },
        true
      )
    ).toBe(true);
    // Rollback safety: an opted-in secondary mailbox stays visible so the
    // member can still inspect or stop it even when both gates are off.
    expect(
      showMultiInboxList(
        { multiInboxAvailable: false, mailboxes: withSharedSecondary },
        false
      )
    ).toBe(true);
  });
});

describe('visibleSharedInboxes', () => {
  it('shows unenrolled candidates only when both gates are on, and keeps enrolled inboxes on rollback', () => {
    const enrolled = sharedInbox({ linkId: 'shared-on', enabled: true });
    const candidate = sharedInbox({
      linkId: 'shared-off',
      emailAddress: 'team@example.org',
      enabled: false,
    });
    const both = [enrolled, candidate];

    expect(visibleSharedInboxes(undefined, true)).toEqual([]);
    expect(
      visibleSharedInboxes(
        { multiInboxAvailable: true, sharedInboxes: both },
        true
      )
    ).toEqual(both);
    expect(
      visibleSharedInboxes(
        { multiInboxAvailable: true, sharedInboxes: both },
        false
      )
    ).toEqual([enrolled]);
    expect(
      visibleSharedInboxes(
        { multiInboxAvailable: false, sharedInboxes: both },
        true
      )
    ).toEqual([enrolled]);
  });
});

describe('threadMailboxSharingStatus', () => {
  it('recognizes any opted-in mailbox from sharedLinkIds and falls back to legacy primary fields', () => {
    expect(threadMailboxSharingStatus(undefined, 'link-1')).toBe('no_sharing');

    const multi: EmailConsent = {
      enabled: false,
      mailboxEmail: 'member@example.com',
      mailboxLinkId: 'link-primary',
      sharedLinkIds: ['link-secondary'],
    };
    expect(threadMailboxSharingStatus(multi, 'link-secondary')).toBe('shared');
    expect(threadMailboxSharingStatus(multi, 'link-primary')).toBe(
      'other_mailbox'
    );
    expect(threadMailboxSharingStatus(multi, undefined)).toBe('other_mailbox');

    const legacy: EmailConsent = {
      enabled: true,
      mailboxEmail: 'member@example.com',
      mailboxLinkId: 'link-primary',
      sharedLinkIds: [],
    };
    expect(threadMailboxSharingStatus(legacy, 'link-primary')).toBe('shared');
    expect(threadMailboxSharingStatus(legacy, 'link-secondary')).toBe(
      'other_mailbox'
    );

    const off: EmailConsent = {
      enabled: false,
      mailboxEmail: 'member@example.com',
      mailboxLinkId: 'link-primary',
      sharedLinkIds: [],
    };
    expect(threadMailboxSharingStatus(off, 'link-primary')).toBe('no_sharing');
  });
});

describe('rulesKeepSharingOff', () => {
  it('holds only a stopped mailbox with saved rules, and only without rule authoring', () => {
    const keptOff = mailbox({ enabled: false, mode: 'selected' });
    expect(rulesKeepSharingOff(keptOff, false)).toBe(true);
    expect(rulesKeepSharingOff(sharedInbox({ mode: 'selected' }), false)).toBe(
      true
    );
    expect(rulesKeepSharingOff(keptOff, true)).toBe(false);
    expect(rulesKeepSharingOff(mailbox({ enabled: false }), false)).toBe(false);
    expect(
      rulesKeepSharingOff(mailbox({ enabled: true, mode: 'selected' }), false)
    ).toBe(false);
  });
});
