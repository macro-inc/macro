export type EmailPrivacy = {
  enabled: boolean;
  mailboxEmail: string | null;
  mailboxLinkId: string | null;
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
>;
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
