import type {
  RecordRemoval,
  RecordRemovalDetail,
  RemovedCompany,
  RemovedContact,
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
  /** The person whose inbox it is. */
  owner: User;
  /** Whether it shares with CRM now. */
  sharing: boolean;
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
  inbox: Link;
  /** The address of the mailbox the records came from. */
  mailbox: string;
  /** The person whose mailbox it was. */
  mailboxOwner: User;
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

/** A person in the Trash who came back on their own, without a company. */
export type CrmTrashContact = {
  contact: Contact;
  name: string | undefined;
  email: string | undefined;
  company: Company | undefined;
  archived: boolean;
};

/** What a restore brought back. */
export type CrmTrashRestoreOutcome = {
  restoredCompanies: Company[];
  restoredContacts: Contact[];
  /** Companies not restored because CRM has their domain again. */
  skippedCompanies: number;
  /** People not restored because CRM has their address again. */
  skippedContacts: number;
  remainingCompanies: number;
  remainingContacts: number;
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
  };
}

function trashEntry(
  client: MacroClient,
  removal: RecordRemoval,
): CrmTrashEntry {
  return {
    removal: CrmTrashRemoval.byId(client, removal.id),
    inbox: Link.byId(client, removal.linkId),
    mailbox: removal.mailbox,
    mailboxOwner: User.byId(client, removal.mailboxUserId),
    removedBy: User.byId(client, removal.removedBy),
    removedAt: removal.removedAt,
    purgeAfter: removal.purgeAfter,
    companies: removal.companies,
    contacts: removal.contacts,
  };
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
 * were removed together. They stay 30 days, then are deleted for good.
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
   * people. Anything CRM has again by domain or address is skipped and leaves
   * the Trash with the rest.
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
          records: records?.map((record) =>
            record instanceof Company
              ? { type: 'company' as const, id: record.id }
              : { type: 'contact' as const, id: record.id },
          ),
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
    };
  }
}

/**
 * Mailboxes that share email with the team's CRM, and removing what one of
 * them added.
 *
 * @routing Use when removing the companies and people a mailbox added to CRM, listing which mailboxes share with CRM, or restoring removed records from the CRM Trash; not archiving one record (use the record) or changing a member's own sharing (use `crm.emailPrivacy`).
 *
 * @agent
 * ## Removing what a mailbox added
 *
 * Every company and person CRM found in a mailbox's email remembers that mailbox. `previewRemoval` counts what only that mailbox added: people every source of whom is that mailbox, and companies all of whose people are such, leaving anything someone edited, commented on, put in a pipeline or created by hand, and companies someone turned email sync off for. An archived company is such a company too, except for a team admin or owner: their removal takes it, which lets mail from its domains add it again, so tell them `archivedCompanies` before they confirm; a restore brings it back archived. Show the user the counts, then call `removeAddedRecords` with the preview's `revision` once they confirm. A team admin or owner removing for a mailbox that still shares stops its sharing first; a member must stop their own mailbox sharing before removing, or the removal is refused with `mailbox_still_sharing`. Removed records go to the Trash (`crm.trash`) for 30 days and can be restored until then. A person may remove what their own mailbox added; team admins and owners may do it for any mailbox listed by `list`. A refusal's `code` says why: `removal_preview_stale` means the records changed since the preview, so preview again and ask again; `mailbox_unavailable` means the mailbox is gone; `removal_permission_required` means the caller can't remove for that mailbox.
 *
 * ## The CRM Trash
 *
 * `crm.trash.list` lists removals still in the Trash: team admins and owners see every removal, anyone else their own. `removal.records()` lists a removal's companies and people, and `removal.restore()` brings back all of them, or `removal.restore([company, contact])` only those named. A company comes back with its people. Anything CRM has again by domain or address since is not restored: it leaves the Trash too and is counted as skipped.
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

/** The CRM Trash: removals of what a mailbox added, kept 30 days. */
export class CrmTrashNamespace {
  constructor(private readonly client: MacroClient) {}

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
