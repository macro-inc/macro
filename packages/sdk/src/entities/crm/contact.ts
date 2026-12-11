import type {
  CrmRecordVisibility,
  CrmRecordVisibilityResponse,
  GetContactResponses,
} from '../../../generated/storage/types.gen';
import type { RichMessage } from '../../mentions';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { PropertiedEntity } from '../entity';
import {
  DiscussionComment,
  type DiscussionParent,
  type DiscussionThread,
  listDiscussionThreads,
  postDiscussionComment,
} from '../messages/discussion';
import {
  MessageThread,
  type TimelineOptions,
  type TimelinePage,
  timeline,
} from '../messages/thread';
import { Company } from './company';

type ContactDetail = GetContactResponses[200];

/** A CRM contact: a person observed interacting with the team. */
export class Contact extends PropertiedEntity<ContactDetail> {
  /**
   * A shared message thread scoped to this resource.
   *
   * @readonly
   */
  messageThreadById(id: string): MessageThread {
    return MessageThread.byId(
      this.client,
      { type: 'crm_contact', entity: this },
      id,
    );
  }

  /**
   * A mixed message and activity timeline page.
   *
   * @readonly
   */
  timelinePage(
    selection?: TimelineOptions<DiscussionComment>,
  ): Promise<TimelinePage<DiscussionComment>> {
    return timeline(
      this.client,
      { type: 'crm_contact', entity: this },
      (record) =>
        DiscussionComment.from(
          this.client,
          { type: 'crm_contact', id: this.id },
          record,
        ),
      selection,
    );
  }

  /** Favorites identify CRM contacts as `crm_contact`. */
  readonly entityType = 'crm_contact';

  /**
   * The properties service identifies CRM contacts as `CONTACT`. A contact
   * takes the team's custom properties; a deal's
   * Stage, Owner and Revenue live on pipeline entries, and the LinkedIn profile,
   * role and phone numbers are the contact's own fields ({@link linkedinUrl},
   * {@link role}, {@link phones}).
   */
  protected readonly propertyEntityType = 'CONTACT';

  protected async fetch(): Promise<ContactDetail> {
    return unwrap(
      await this.client.storage.getContact({
        path: { contact_id: this.id },
      }),
    );
  }

  /** Contact handle by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Contact {
    return new Contact(client, id);
  }

  /** Contact from an API record (pre-seeded, no fetch). */
  static from(client: MacroClient, data: ContactDetail): Contact {
    return new Contact(client, data.id, data);
  }

  /** The contact's display name, if one has been observed. */
  readonly name = this.field('name');

  /** The contact's primary email address; absent for a contact added by name alone. */
  readonly email = this.field('email');

  /**
   * The contact's LinkedIn profile, as `https://www.linkedin.com/in/<slug>`;
   * absent when nobody set one.
   */
  readonly linkedinUrl = this.mappedField(
    'linkedinUrl',
    (url) => url ?? undefined,
  );

  /**
   * The person's role at their company, such as `Owner`; absent when nobody
   * set one.
   */
  readonly role = this.mappedField('role', (role) => role ?? undefined);

  /** Normalized phone numbers and readable labels. */
  readonly phones = this.mappedField('phones', (phones) => phones ?? []);

  /** Every address the contact is known by: the primary first, then the rest oldest first. */
  readonly emails = this.mappedField('emails', (emails) => emails ?? []);

  /**
   * Whether the contact has an address on one of its company's domains. Such a
   * contact cannot be unlinked from the company or moved to another.
   */
  readonly companyDomain = this.mappedField(
    'companyDomain',
    (companyDomain) => companyDomain ?? false,
  );

  /**
   * The addresses on one of the company's domains. The last one cannot be
   * removed while the contact is linked to the company.
   */
  readonly companyDomainEmails = this.mappedField(
    'companyDomainEmails',
    (emails) => emails ?? [],
  );

  /** The CRM company this contact belongs to, if it has one. */
  readonly company = this.mappedField('companyId', (id) =>
    id ? Company.byId(this.client, id) : undefined,
  );

  /** Whether the contact is hidden from CRM listings. */
  readonly hidden = this.field('hidden');

  /** When the contact was first created in the CRM. */
  readonly createdAt = this.field('createdAt');

  /** When the contact was last updated. */
  readonly updatedAt = this.field('updatedAt');

  /** When the team first interacted with this contact. */
  readonly firstInteraction = this.field('firstInteraction');

  /** When the team last interacted with this contact. */
  readonly lastInteraction = this.field('lastInteraction');

  /**
   * Hide from CRM listings. Display-only; reversible with {@link unhide}.
   *
   * @write
   * @idempotent
   */
  async hide(): Promise<void> {
    await this.setHidden(true);
  }

  /**
   * Restore the contact to CRM listings.
   *
   * @write
   * @idempotent
   */
  async unhide(): Promise<void> {
    await this.setHidden(false);
  }

  private async setHidden(hidden: boolean): Promise<void> {
    await this.mutate((c) =>
      c.storage.setContactHidden({
        path: { contact_id: this.id },
        body: { hidden },
      }),
    );
  }

  /**
   * Rename contact for current team.
   *
   * @write
   * @idempotent
   */
  async rename(name: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactName({
        path: { contact_id: this.id },
        body: { name },
      }),
    );
  }

  /**
   * Set the LinkedIn profile link.
   *
   * Accepts the link as pasted (`linkedin.com/in/name`, with or without
   * `https://` or `www.`) and stores it as `https://www.linkedin.com/in/<slug>`.
   * A company page, a search result or another site is refused with a 400.
   *
   * @write
   * @idempotent
   */
  async setLinkedinUrl(url: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactLinkedin({
        path: { contact_id: this.id },
        body: { url },
      }),
    );
  }

  /**
   * Remove the LinkedIn link.
   *
   * @destructive
   * @idempotent
   */
  async clearLinkedinUrl(): Promise<void> {
    await this.mutate((c) =>
      c.storage.removeCrmContactLinkedin({
        path: { contact_id: this.id },
      }),
    );
  }

  /**
   * Set the person's role, such as `Owner`.
   *
   * Free text of up to 100 characters, such as `Head of Sales`, stored trimmed
   * with each run of spaces or line breaks made one space. Blank or longer text
   * is refused with a 400.
   *
   * @write
   * @idempotent
   */
  async setRole(role: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactRole({
        path: { contact_id: this.id },
        body: { role },
      }),
    );
  }

  /**
   * Remove the person's role.
   *
   * @destructive
   * @idempotent
   */
  async clearRole(): Promise<void> {
    await this.mutate((c) =>
      c.storage.removeCrmContactRole({
        path: { contact_id: this.id },
      }),
    );
  }

  /** Read phone numbers.
   * @readonly
   */
  async readPhones(): Promise<NonNullable<ContactDetail['phones']>> {
    const contact = unwrap(
      await this.client.storage.getCrmContactPhones({
        path: { contact_id: this.id },
      }),
    );
    return contact.phones ?? [];
  }

  /** Replace phone numbers; include country codes.
   * @experimental enable-crm-phone-numbers
   * @write
   * @idempotent
   */
  async setPhones(phones: string[]): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactPhones({
        path: { contact_id: this.id },
        body: { phones },
      }),
    );
  }

  /** Clear phone numbers.
   * @experimental enable-crm-phone-numbers
   * @destructive
   * @idempotent
   */
  async clearPhones(): Promise<void> {
    await this.setPhones([]);
  }

  /**
   * Whether the contact is private or shared with the team, whether you may
   * change it at all (`authoring`), and if so whether you could make it private
   * (`eligibility`). A contact under a private company is private (`inherited`).
   *
   * @internal
   * @readonly
   */
  async visibility(): Promise<CrmRecordVisibilityResponse> {
    return unwrap(
      await this.client.storage.getCrmContactVisibility({
        path: { contact_id: this.id },
      }),
    );
  }

  /**
   * Make the contact private to you, or share it with the team again. Only
   * whoever added it, or whose email alone found it, may make it private
   * (409 with the reason otherwise); only its owner may share it again.
   * A contact under a private company follows the company.
   * Refused (403) while private records are off for you.
   *
   * @internal
   * @experimental enable-crm-private-records
   * @write
   * @idempotent
   * @mcp-exclude Only the person's own request may change who sees a record; the server refuses programs acting for them.
   * @agent-exclude The server refuses a program acting with the person's access.
   */
  async setVisibility(
    to: CrmRecordVisibility,
  ): Promise<CrmRecordVisibilityResponse> {
    return unwrap(
      await this.client.storage.setCrmContactVisibility({
        path: { contact_id: this.id },
        body: { visibility: to },
      }),
    );
  }

  /**
   * Make an address primary. It is added when the contact does
   * not hold it yet, and the previous primary stays on the contact.
   *
   * @write
   * @idempotent
   */
  async setEmail(email: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactEmail({
        path: { contact_id: this.id },
        body: { email },
      }),
    );
  }

  /**
   * Add an address the contact is known by. It must not belong to
   * another contact in the team, and becomes the primary only when the contact
   * has none.
   *
   * @write
   * @idempotent
   */
  async addEmail(email: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.addCrmContactEmail({
        path: { contact_id: this.id },
        body: { email },
      }),
    );
  }

  /**
   * Remove an address. Nothing else is deleted: the contact
   * stops showing that address's email history. Removing the primary promotes
   * the oldest address left. The last address on a domain of the contact's
   * company cannot be removed while the contact is linked to it.
   *
   * @destructive
   * @idempotent
   */
  async removeEmail(email: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.removeCrmContactEmail({
        path: { contact_id: this.id },
        body: { email },
      }),
    );
  }

  /**
   * Link or switch the company. A contact without a company takes
   * one, and one whose primary address is on a personal provider can switch;
   * a contact on its company's domain is rejected.
   *
   * @write
   * @idempotent
   */
  async setCompany(company: Company): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmContactCompany({
        path: { contact_id: this.id },
        body: { companyId: company.id },
      }),
    );
  }

  /**
   * Unlink the company. The contact is left without a company;
   * one on its company's domain is rejected.
   *
   * @write
   * @idempotent
   */
  async unlinkCompany(): Promise<void> {
    await this.mutate((c) =>
      c.storage.unlinkCrmContactCompany({
        path: { contact_id: this.id },
      }),
    );
  }

  /** The CRM record this contact's discussions hang off. */
  private get commentParent(): DiscussionParent {
    return { type: 'crm_contact', id: this.id };
  }

  /**
   * Comment threads, newest first.
   *
   * @readonly
   */
  async comments(): Promise<DiscussionThread[]> {
    return listDiscussionThreads(this.client, this.commentParent);
  }

  /**
   * Add a comment. Starts a new thread, or replies to an existing one when
   * `threadId` (the thread's root comment id) is given; `silent: true`
   * notifies nobody.
   *
   * @param body - Plain text, or a rich body composed with {@link msg}.
   * @param opts.silent - Send no push, email or inbox entry to anyone; the
   *   comment still appears in the discussion.
   *
   * @write
   */
  async comment(
    body: string | RichMessage,
    opts?: { threadId?: string; silent?: boolean },
  ): Promise<DiscussionComment> {
    return postDiscussionComment(this.client, this.commentParent, body, opts);
  }

  /**
   * Comment handle by id.
   *
   * @readonly
   */
  commentById(id: string): DiscussionComment {
    return DiscussionComment.byId(this.client, this.commentParent, id);
  }
}
