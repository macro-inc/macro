import { t } from '@app/lib/i18n';

/** A mailbox that shares, or has shared, email with the team's CRM. */
export type SharedMailbox = {
  linkId: string;
  email: string;
  userId: string;
  sharing: boolean;
  isSharedInbox?: boolean;
};

/** What removing what only one mailbox added would take. */
export type RemovalPreview = {
  mailbox: SharedMailbox;
  companies: number;
  contacts: number;
  /**
   * Archived companies among them, whose domains mail can add again once
   * they are removed. Only an admin's or owner's removal takes any.
   */
  archivedCompanies: number;
  /** Sent back with the removal, which the server refuses once it is stale. */
  revision: string;
};

/** One removal in the CRM Trash: what one mailbox added, or records a member deleted. */
export type TrashRemoval = {
  id: string;
  kind: 'mailbox' | 'deletion';
  /** The mailbox a removal took from; null for a deletion. */
  linkId: string | null;
  mailbox: string | null;
  mailboxUserId: string | null;
  removedBy: string;
  removedAt: string;
  purgeAfter: string;
  companies: number;
  contacts: number;
};

export type TrashCompany = {
  id: string;
  name: string | null;
  domain: string | null;
  /** Its people in the same removal, restored with it. */
  contacts: number;
  hidden: boolean;
};

/** A removed person whose company was not removed with them. */
export type TrashContact = {
  id: string;
  name: string | null;
  email: string | null;
  hidden: boolean;
};

export type TrashRemovalDetail = {
  removal: TrashRemoval;
  companies: TrashCompany[];
  contacts: TrashContact[];
};

export type TrashRecord = { type: 'company' | 'contact'; id: string };

/** What deleting some companies and people would take. */
export type DeletionPreview = {
  /** The records asked about, which Delete sends back. */
  records: TrashRecord[];
  companies: number;
  /** People, those of the companies included. */
  contacts: number;
  /** Pipelines with an entry for one of them. */
  pipelines: number;
  /** Records with a discussion, which goes to the Trash with them. */
  discussions: number;
  /** The companies' domains Delete can block mail from. */
  domains: string[];
  /** Companies email sync added, which mail would add again. */
  syncedCompanies: number;
  /** Sent back with the deletion, which the server refuses once it is stale. */
  revision: string;
};

/** The records Delete asks about; `name` when there is one. */
export type DeletionTarget = { records: TrashRecord[]; name?: string };

/** Mail sync added a company, so it would add it again unless blocked. */
export const blockByDefault = (preview: DeletionPreview) =>
  preview.syncedCompanies > 0 && preview.domains.length > 0;

/** The most records one deletion may name; a company's people don't count. */
export const MAX_DELETE_RECORDS = 500;

/** The companies and people a deletion took, the companies' people included. */
export type DeletedRecords = {
  companies: readonly string[];
  contacts: readonly string[];
};

export type DeletionDone = {
  removalId: string | null;
  companies: number;
  contacts: number;
  /**
   * When the queue sent it later and its answer never came, only the records
   * it named: which people went with their companies is unknown.
   */
  deleted: DeletedRecords;
  /**
   * Reads again what the deletion changed. Run it once the pages showing the
   * deleted records have left, so their reads go instead of being read again.
   */
  refresh(): void;
};

export type RemovalDone = {
  removalId: string | null;
  companies: number;
  contacts: number;
};

export type RestoreDone = {
  /** False for a restore the queue sent later, whose answer was not kept. */
  counted: boolean;
  restoredCompanies: number;
  restoredContacts: number;
  skippedCompanies: number;
  skippedContacts: number;
  /** Records still in the removal; 0 once it has left the Trash. */
  remaining: number;
};

/**
 * Why a removal, deletion or restore did not happen. `stale`: what it would
 * take changed since the preview. `deletion_permission`: deleting, or
 * restoring a deletion, takes the team's delete role. `unconfirmed`: the
 * answer was lost, so the write may have gone through. `too_large`: a
 * deletion takes more records than one may.
 */
export type RemovalRefusal =
  | 'stale'
  | 'too_large'
  | 'still_sharing'
  | 'unavailable'
  | 'permission'
  | 'deletion_permission'
  | 'unconfirmed'
  | 'failed';

export type RemovalResult<T> =
  | { ok: true; value: T }
  | { ok: false; refusal: RemovalRefusal };

/** The display name a removed company had, else its domain. */
export function trashCompanyName(company: TrashCompany) {
  return company.name ?? company.domain ?? '';
}

/** A removed person's name, else their address. */
export function trashContactName(contact: TrashContact) {
  return contact.name ?? contact.email ?? '';
}

/** What the records a removal lists were called, by id. */
export function trashRecordNames(
  detail: TrashRemovalDetail
): ReadonlyMap<string, string> {
  const names = new Map<string, string>();
  for (const company of detail.companies) {
    const name = trashCompanyName(company);
    if (name) names.set(company.id, name);
  }
  for (const contact of detail.contacts) {
    const name = trashContactName(contact);
    if (name) names.set(contact.id, name);
  }
  return names;
}

/** Records still in a removal once a detail page lists them, capped by the server. */
export function unlistedTrashRecords(detail: TrashRemovalDetail) {
  const listed =
    detail.companies.length +
    detail.companies.reduce((sum, company) => sum + company.contacts, 0) +
    detail.contacts.length;
  return Math.max(
    0,
    detail.removal.companies + detail.removal.contacts - listed
  );
}

/** "3 companies and 12 people", leaving out a kind there are none of. */
export function removalRecords(companies: number, contacts: number) {
  const companyText = t('crm.removalCompanies', { count: companies });
  const peopleText = t('crm.removalPeople', { count: contacts });
  if (contacts === 0) return companyText;
  if (companies === 0) return peopleText;
  return t('crm.removalCompaniesAndPeople', {
    companies: companyText,
    people: peopleText,
  });
}
