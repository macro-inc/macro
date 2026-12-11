import type {
  RecordRemoval,
  RecordRemovalDetail,
  RemovedCompany,
  RemovedContact,
  RemovedRecord,
  RestoreConflictReason,
  SharedMailbox,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { Company } from '../crm/company';
import { Contact } from '../crm/contact';
import { Link } from '../email/link';
import { forgetCachedDetail, MacroEntity } from '../entity';
import { User } from '../users/user';

/** A mailbox that shares email with the team's CRM, or once did. */
export type CrmSharedMailbox = {
  /** The connected inbox. */
  inbox: Link;
  /** The inbox's address. */
  email: string;
  /** The person whose inbox it is, or the promoted shared inbox owner. */
  owner: User;
  /** Whether it shares with CRM now. */
  sharing: boolean;
  /** True when this mailbox is a promoted shared inbox rather than a member's mailbox. */
  isSharedInbox: boolean;
};

/** What removing a mailbox's records would take, without changing anything. */
export type CrmMailboxRemovalPreview = {
  mailbox: CrmSharedMailbox;
  /** Companies only this mailbox added, none of them touched by anyone. */
  companies: number;
  /** People only this mailbox added, and the people of those companies. */
  contacts: number;
  /**
   * Archived companies among the companies. Only a team admin's or owner's
   * removal takes any; mail from their domains can add them again once removed.
   */
  archivedCompanies: number;
  /** Binds `removeAddedRecords` to exactly these records. */
  revision: string;
};

/** A reviewed removal to carry out. */
export type CrmMailboxRemoval = {
  inbox: Link;
  /** The revision `previewRemoval` returned. */
  revision: string;
  /**
   * One UUID per removal, reused only to retry the same one after a lost
   * response: a retry returns the first result. Left out, a new one is made,
   * and a second call finds the records already gone and is refused as stale.
   */
  requestKey?: string;
};

/** What a removal took to the Trash. */
export type CrmMailboxRemovalOutcome = {
  /** The Trash entry, or `undefined` when there was nothing to remove. */
  removal: CrmTrashRemoval | undefined;
  companies: Company[];
  contacts: Contact[];
  /** Whether the removal also stopped the mailbox sharing. */
  stoppedSharing: boolean;
  /** When the removed records are deleted for good. */
  purgeAfter: string | undefined;
};

/** A removal in the Trash, as the Trash lists it. */
export type CrmTrashEntry = {
  removal: CrmTrashRemoval;
  /** `mailbox`: what one mailbox added; `deletion`: records a member deleted. */
  kind: 'mailbox' | 'deletion';
  /** The mailbox the records came from; `undefined` for a deletion. */
  inbox: Link | undefined;
  /** The address of the mailbox the records came from; `undefined` for a deletion. */
  mailbox: string | undefined;
  /** The person whose mailbox it was; `undefined` for a deletion. */
  mailboxOwner: User | undefined;
  removedBy: User;
  removedAt: string;
  /** When the records still in the Trash are deleted for good. */
  purgeAfter: string;
  /** Companies still in the Trash. */
  companies: number;
  /** People still in the Trash, a removed company's people included. */
  contacts: number;
};

/** A company in the Trash. */
export type CrmTrashCompany = {
  company: Company;
  name: string | undefined;
  domain: string | undefined;
  /** People removed with it, who come back with it. */
  people: number;
  archived: boolean;
};

/** What deleting companies and people would take, without changing anything. */
export type CrmDeletionPreview = {
  /** The companies named, which go to the Trash. */
  companies: number;
  /** The people named, and the people of the companies named. */
  contacts: number;
  /** Pipelines with an entry for one of them; deleting the records leaves the entries in place. */
  pipelines: number;
  /** Records with a discussion, which waits in the Trash with them. */
  discussions: number;
  /** Team companies' domains a deletion may block mail from. */
  domains: string[];
  /** Companies email sync created, which mail from their domains adds again unless blocked. */
  syncedCompanies: number;
  /** Binds a deletion to exactly these records and domains. */
  revision: string;
};

/** A reviewed deletion to carry out. */
export type CrmDeletion = {
  /** The companies and people `previewDeletion` counted. */
  records: readonly (Company | Contact)[];
  /** The revision `previewDeletion` returned. */
  revision: string;
  /** Block mail from the preview's `domains` until the deletion is restored. */
  blockDomains?: boolean;
  /**
   * One UUID per deletion, reused only to retry the same one after a lost
   * response: a retry returns the first result. Left out, a new one is made.
   */
  requestKey?: string;
};

/** What a deletion took to the Trash. */
export type CrmDeletionOutcome = {
  removal: CrmTrashRemoval;
  companies: Company[];
  /** People deleted, a deleted company's people included. */
  contacts: Contact[];
  /** Domains it blocked mail from. */
  blockedDomains: string[];
  /** When the deleted records are deleted for good. */
  purgeAfter: string;
};

/** A person in the Trash who came back on their own, without a company. */
export type CrmTrashContact = {
  contact: Contact;
  name: string | undefined;
  email: string | undefined;
  company: Company | undefined;
  archived: boolean;
};

/** A record a restore left out, and why. */
export type CrmTrashRestoreConflict = {
  record: Company | Contact;
  /** `domain_in_use`, `address_in_use`, or `company_left_out` for a person whose company stayed out. */
  reason: RestoreConflictReason;
};

/** What a restore brought back. */
export type CrmTrashRestoreOutcome = {
  restoredCompanies: Company[];
  restoredContacts: Contact[];
  /** Companies not restored because CRM has their domain again. */
  skippedCompanies: number;
  /** People not restored because CRM has their address again, or their company stayed out. */
  skippedContacts: number;
  remainingCompanies: number;
  remainingContacts: number;
  /** Each record left out. A deletion's stay in the Trash; a mailbox removal's leave it. */
  conflicts: CrmTrashRestoreConflict[];
};

function sharedMailbox(
  client: MacroClient,
  mailbox: SharedMailbox,
): CrmSharedMailbox {
  return {
    inbox: Link.byId(client, mailbox.linkId),
    email: mailbox.email,
    owner: User.byId(client, mailbox.userId),
    sharing: mailbox.sharing,
    isSharedInbox: mailbox.isSharedInbox ?? false,
  };
}

function trashEntry(
  client: MacroClient,
  removal: RecordRemoval,
): CrmTrashEntry {
  return {
    removal: CrmTrashRemoval.byId(client, removal.id),
    kind: removal.kind,
    inbox: removal.linkId ? Link.byId(client, removal.linkId) : undefined,
    mailbox: removal.mailbox ?? undefined,
    mailboxOwner: removal.mailboxUserId
      ? User.byId(client, removal.mailboxUserId)
      : undefined,
    removedBy: User.byId(client, removal.removedBy),
    removedAt: removal.removedAt,
    purgeAfter: removal.purgeAfter,
    companies: removal.companies,
    contacts: removal.contacts,
  };
}

function removedRecord(record: Company | Contact): RemovedRecord {
  return record instanceof Company
    ? { type: 'company', id: record.id }
    : { type: 'contact', id: record.id };
}

function trashCompany(
  client: MacroClient,
  company: RemovedCompany,
): CrmTrashCompany {
  return {
    company: Company.byId(client, company.id),
    name: company.name ?? undefined,
    domain: company.domain ?? undefined,
    people: company.contacts,
    archived: company.hidden,
  };
}

function trashContact(
  client: MacroClient,
  contact: RemovedContact,
): CrmTrashContact {
  return {
    contact: Contact.byId(client, contact.id),
    name: contact.name ?? undefined,
    email: contact.email ?? undefined,
    company: contact.companyId
      ? Company.byId(client, contact.companyId)
      : undefined,
    archived: contact.hidden,
  };
}

/**
 * One removal in the CRM Trash: the companies and people a mailbox added that
 * were removed together, or that a member deleted. They are deleted for good
 * automatically 30 days later; nothing deletes them sooner.
 */
export class CrmTrashRemoval extends MacroEntity<RecordRemovalDetail> {
  protected async fetch(): Promise<RecordRemovalDetail> {
    return unwrap(
      await this.client.storage.getCrmTrashRemoval({
        path: { removal_id: this.id },
      }),
    );
  }

  /** A handle to a removal in the Trash by id. Details load on first access. */
  static byId(client: MacroClient, id: string): CrmTrashRemoval {
    return new CrmTrashRemoval(client, id);
  }

  /**
   * The companies and people still in the Trash from this removal. A
   * company's people are counted on it, not listed.
   *
   * @readonly
   */
  async records(): Promise<{
    companies: CrmTrashCompany[];
    contacts: CrmTrashContact[];
  }> {
    const detail = await this.detail.get();
    return {
      companies: detail.companies.map((company) =>
        trashCompany(this.client, company),
      ),
      contacts: detail.contacts.map((contact) =>
        trashContact(this.client, contact),
      ),
    };
  }

  /**
   * Bring records back from this removal: the companies and people named, or
   * everything when `records` is left out. A company comes back with its
   * people. Anything CRM has again by domain or address is skipped: a
   * mailbox removal's leaves the Trash with the rest, a deletion's stays in it.
   *
   * @write
   */
  async restore(
    records?: readonly (Company | Contact)[],
  ): Promise<CrmTrashRestoreOutcome> {
    const outcome = await this.mutate((client) =>
      client.storage.restoreCrmTrashRecords({
        path: { removal_id: this.id },
        body: {
          records: records?.map(removedRecord),
        },
      }),
    );
    const restoredCompanies = outcome.restoredCompanies.map((id) =>
      Company.byId(this.client, id),
    );
    const restoredContacts = outcome.restoredContacts.map((id) =>
      Contact.byId(this.client, id),
    );
    if (records) forgetCachedDetail(records);
    return {
      restoredCompanies,
      restoredContacts,
      skippedCompanies: outcome.skippedCompanies,
      skippedContacts: outcome.skippedContacts,
      remainingCompanies: outcome.remainingCompanies,
      remainingContacts: outcome.remainingContacts,
      conflicts: outcome.conflicts.map((conflict) => ({
        record:
          conflict.record.type === 'company'
            ? Company.byId(this.client, conflict.record.id)
            : Contact.byId(this.client, conflict.record.id),
        reason: conflict.reason,
      })),
    };
  }
}

/**
 * Mailboxes that share email with the team's CRM, and removing what one of
 * them added.
 *
 * @routing Use when deleting companies or people from CRM, removing the companies and people a mailbox added, listing which mailboxes share with CRM, or restoring records from the CRM Trash; not archiving one record (use the record) or changing a member's own sharing (use `crm.emailPrivacy`).
 *
 * @agent
 * ## Removing what a mailbox added
 *
 * Every company and person CRM found in a mailbox's email remembers that mailbox. `previewRemoval` counts what only that mailbox added: people every source of whom is that mailbox, and companies all of whose people are such, leaving anything someone edited, commented on, put in a pipeline or created by hand, and companies someone turned email sync off for. An archived company is such a company too, except for a team admin or owner: their removal takes it, which lets mail from its domains add it again, so tell them `archivedCompanies` before they confirm; a restore brings it back archived. Show the user the counts, then call `removeAddedRecords` with the preview's `revision` once they confirm. A team admin or owner removing for a mailbox that still shares stops its sharing first; a member must stop their own mailbox sharing before removing, or the removal is refused with `mailbox_still_sharing`. Removed records go to the Trash (`crm.trash`) for 30 days and can be restored until then. A person may remove what their own mailbox added; team admins and owners may do it for any mailbox listed by `list`. A refusal's `code` says why: `removal_preview_stale` means the records changed since the preview, so preview again and ask again; `mailbox_unavailable` means the mailbox is gone; `removal_permission_required` means the caller can't remove for that mailbox.
 *
 * ## Deleting companies and people
 *
 * `previewDeletion([company, contact])` counts what deleting them would take: a company takes its people, `pipelines` counts the pipelines with an entry for one of them, `discussions` the records with a discussion, and `domains` the companies' domains mail could be blocked from. A program can't delete companies or people itself: the server refuses it with `confirmation_required`. When the user asks to delete them, present a review instead: `const review = await execution.reviews.create({kind: 'crm_deletion', title, drafts: [{records: [{type: 'company', id}, {type: 'contact', id}]}]})`, naming 1–500 records you found as the user, then return `reviews: [await review.reference()]`. Its card shows what the deletion takes, counted as the user, and the records are deleted only when they press Delete in the card, never by a yes in chat; tell them it waits for them there. Creating it is refused when their role can't delete or a record is one they can't see. `hide()` on a record archives it instead, which can be undone. Only the roles the team's CRM settings allow may preview a deletion: team admins and owners unless the team changed it. A refusal's `code` says why: `invalid_request` means no records or too many were named; `records_unavailable` means a record is gone or the caller can't see it; `deletion_too_large` means the records and the companies' people are more than one deletion takes; `deletion_permission_required` means the caller's role can't delete; `removal_permission_required` means the caller isn't in the team.
 *
 * ## The CRM Trash
 *
 * `crm.trash.list` lists removals and deletions still in the Trash: team admins and owners see every one, anyone else their own. The Trash only shows and restores: everything in it is deleted for good automatically 30 days after it went in, and nobody can delete it sooner. `removal.records()` lists a removal's companies and people, and `removal.restore()` brings back all of them, or `removal.restore([company, contact])` only those named. A company comes back with its people, and a deleted record with its discussions; restoring a deletion lifts the mail block it added. Anything CRM has again by domain or address since is not restored and is counted as skipped: a mailbox removal's leaves the Trash, a deletion's stays in it.
 */
export class CrmSharedMailboxNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Every mailbox that shares with the team's CRM, or has. Team admins and
   * owners only.
   *
   * @readonly
   */
  async list(): Promise<CrmSharedMailbox[]> {
    const mailboxes = unwrap(
      await this.client.storage.listCrmSharedMailboxes(),
    );
    return mailboxes.map((mailbox) => sharedMailbox(this.client, mailbox));
  }

  /**
   * Count the companies and people only this mailbox added, without changing
   * anything.
   *
   * @readonly
   */
  async previewRemoval(inbox: Link): Promise<CrmMailboxRemovalPreview> {
    const preview = unwrap(
      await this.client.storage.previewCrmMailboxRemoval({
        body: { linkId: inbox.id },
      }),
    );
    return {
      mailbox: sharedMailbox(this.client, preview.mailbox),
      companies: preview.companies,
      contacts: preview.contacts,
      archivedCompanies: preview.archivedCompanies,
      revision: preview.revision,
    };
  }

  /**
   * After the user confirms the `previewRemoval` counts, move exactly those
   * companies and people to the Trash, where they can be restored for 30
   * days. An admin's or owner's removal stops a still-sharing mailbox first;
   * a member's own mailbox must already have stopped sharing.
   *
   * To be able to retry after a lost response, pass a `requestKey` on the
   * first call and keep it: a call without one makes a new key, which can't
   * find the first removal.
   *
   * @destructive
   * @idempotent
   */
  async removeAddedRecords(
    removal: CrmMailboxRemoval,
  ): Promise<CrmMailboxRemovalOutcome> {
    const outcome = unwrap(
      await this.client.storage.removeCrmMailboxRecords({
        body: {
          linkId: removal.inbox.id,
          revision: removal.revision,
          requestKey: removal.requestKey ?? crypto.randomUUID(),
        },
      }),
    );
    return {
      removal: outcome.removalId
        ? CrmTrashRemoval.byId(this.client, outcome.removalId)
        : undefined,
      companies: outcome.companies.map((id) => Company.byId(this.client, id)),
      contacts: outcome.contacts.map((id) => Contact.byId(this.client, id)),
      stoppedSharing: outcome.stoppedSharing,
      purgeAfter: outcome.purgeAfter ?? undefined,
    };
  }
}

/** The CRM Trash: deleted companies and people, and removals of what a mailbox added, kept 30 days. */
export class CrmTrashNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Count what deleting these companies and people would take, without changing anything.
   *
   * @readonly
   */
  async previewDeletion(
    records: readonly (Company | Contact)[],
  ): Promise<CrmDeletionPreview> {
    const preview = unwrap(
      await this.client.storage.previewCrmRecordDeletion({
        body: { records: records.map(removedRecord) },
      }),
    );
    return {
      companies: preview.companies,
      contacts: preview.contacts,
      pipelines: preview.pipelines,
      discussions: preview.discussions,
      domains: preview.domains,
      syncedCompanies: preview.syncedCompanies,
      revision: preview.revision,
    };
  }

  /**
   * Move exactly the companies and people a `previewDeletion` counted to the
   * Trash, where they can be restored for 30 days. Only the person's own
   * session may: the server refuses an agent, a routine, an API key or another
   * service with `confirmation_required`.
   *
   * To be able to retry after a lost response, pass a `requestKey` on the
   * first call and keep it: a call without one makes a new key, which can't
   * find the first deletion.
   *
   * @destructive
   * @idempotent
   * @mcp-exclude Only the person's own request may delete records; the server refuses programs acting for them.
   * @agent-exclude The server refuses a program acting with the person's access; present a `crm_deletion` review (`execution.reviews.create`) for the person to approve instead.
   */
  async deleteRecords(deletion: CrmDeletion): Promise<CrmDeletionOutcome> {
    const outcome = unwrap(
      await this.client.storage.deleteCrmRecords({
        body: {
          records: deletion.records.map(removedRecord),
          revision: deletion.revision,
          requestKey: deletion.requestKey ?? crypto.randomUUID(),
          blockDomains: deletion.blockDomains ?? false,
        },
      }),
    );
    forgetCachedDetail(deletion.records);
    return {
      removal: CrmTrashRemoval.byId(this.client, outcome.removalId),
      companies: outcome.companies.map((id) => Company.byId(this.client, id)),
      contacts: outcome.contacts.map((id) => Contact.byId(this.client, id)),
      blockedDomains: outcome.blockedDomains,
      purgeAfter: outcome.purgeAfter,
    };
  }

  /**
   * Removals still in the Trash, newest first.
   *
   * @readonly
   */
  async list(): Promise<CrmTrashEntry[]> {
    const removals = unwrap(await this.client.storage.listCrmTrash());
    return removals.map((removal) => trashEntry(this.client, removal));
  }
}
