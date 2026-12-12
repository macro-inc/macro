export type EmailContributionMode = 'all' | 'selected';

/** One connected mailbox owned by the viewer, with its CRM sharing state. */
export type EmailPrivacyMailbox = {
  linkId: string;
  emailAddress: string;
  isPrimary: boolean;
  enabled: boolean;
  mode: EmailContributionMode;
  canEnable: boolean;
};

/** One promoted shared inbox enrolled for the team or enrollable by the viewer. */
export type SharedInboxPrivacy = {
  linkId: string;
  emailAddress: string;
  enabled: boolean;
  mode: EmailContributionMode;
  isConnected: boolean;
  canManage: boolean;
  canStop: boolean;
};

export type EmailPrivacy = {
  enabled: boolean;
  mailboxEmail: string | null;
  mailboxLinkId: string | null;
  mailboxes: EmailPrivacyMailbox[];
  sharedInboxes: SharedInboxPrivacy[];
  multiInboxAvailable: boolean;
  teamDomains: string[];
  personalDomains: string[];
  teamDomainWarnings?: Record<string, MailboxDomainConflict>;
  personalDomainWarnings?: Record<string, MailboxDomainConflict>;
  /**
   * Team domains listed because their company is archived, by company id.
   * Empty for members, who can't see archived companies.
   */
  archivedTeamDomains?: Record<string, string>;
  canRemoveTeamDomains: boolean;
};

export type MailboxDomainConflict = 'company' | 'personal_provider';

export type EmailBlockScope = 'team' | 'personal';

/** Splits blocked domains into regular entries and those tied to archived companies. */
export function partitionBlockedDomains(
  domains: readonly string[],
  archivedTeamDomains: Record<string, string> | undefined,
  includeArchived: boolean
): { regular: string[]; archived: string[] } {
  const regular: string[] = [];
  const archived: string[] = [];
  for (const domain of domains) {
    if (includeArchived && archivedTeamDomains?.[domain]) {
      archived.push(domain);
    } else {
      regular.push(domain);
    }
  }
  return { regular, archived };
}

export type EmailConsent = Pick<
  EmailPrivacy,
  'enabled' | 'mailboxEmail' | 'mailboxLinkId'
> & {
  sharedLinkIds: string[];
};
export type ExcludedThreads = {
  threads: { threadId: string; linkId: string; subject: string | null }[];
  nextCursor: string | null;
};

export type EmailPrivacyChange =
  | { action: 'set_thread_exclusion'; thread_id: string; excluded: boolean }
  | { action: 'set_consent'; enabled: boolean; link_id?: string | null }
  | {
      action: 'add_domain' | 'remove_domain';
      scope: EmailBlockScope;
      domain: string;
    };

/** Whether any of the viewer's own connected mailboxes shares with CRM. */
export function hasOwnSharedMailbox(
  settings: Pick<EmailPrivacy, 'enabled' | 'mailboxes'> | undefined
): boolean {
  if (!settings) return false;
  return settings.enabled || settings.mailboxes.some((m) => m.enabled);
}

/**
 * Whether Settings → CRM shows the per-mailbox list rather than the legacy
 * single-mailbox card. Keeps any already-shared secondary mailbox visible so a
 * flag rollback never traps a member sharing.
 */
export function showMultiInboxList(
  settings: Pick<EmailPrivacy, 'multiInboxAvailable' | 'mailboxes'> | undefined,
  flagEnabled: boolean
): boolean {
  if (!settings) return false;
  if (flagEnabled && settings.multiInboxAvailable) return true;
  return settings.mailboxes.some((m) => !m.isPrimary && m.enabled);
}

/**
 * Shared inboxes shown in Settings → CRM. When the rollout flag is off, keeps
 * already-enrolled shared inboxes visible so admins can still inspect or stop
 * them, while hiding unenrolled candidates.
 */
export function visibleSharedInboxes(
  settings:
    | Pick<EmailPrivacy, 'multiInboxAvailable' | 'sharedInboxes'>
    | undefined,
  flagEnabled: boolean
): SharedInboxPrivacy[] {
  if (!settings) return [];
  if (flagEnabled && settings.multiInboxAvailable)
    return settings.sharedInboxes;
  return settings.sharedInboxes.filter((inbox) => inbox.enabled);
}

/**
 * A stopped mailbox keeps its rules in selected mode. The legacy consent
 * switch refuses to turn them into all mail, and only rule authoring can, so
 * without it nothing restarts sharing.
 */
export function rulesKeepSharingOff(
  mailbox: Pick<EmailPrivacyMailbox, 'enabled' | 'mode'>,
  canAuthor: boolean
): boolean {
  return !canAuthor && !mailbox.enabled && mailbox.mode === 'selected';
}

/**
 * Whether a mailbox owned by the viewer currently shares with CRM, for the
 * thread menu's exclusion control.
 */
export function threadMailboxSharingStatus(
  consent: EmailConsent | undefined,
  mailboxLinkId: string | undefined
): 'shared' | 'no_sharing' | 'other_mailbox' {
  if (!consent) return 'no_sharing';
  const sharedIds =
    consent.sharedLinkIds.length > 0
      ? consent.sharedLinkIds
      : consent.enabled && consent.mailboxLinkId
        ? [consent.mailboxLinkId]
        : [];
  if (sharedIds.length === 0) return 'no_sharing';
  if (mailboxLinkId && sharedIds.includes(mailboxLinkId)) return 'shared';
  return 'other_mailbox';
}
