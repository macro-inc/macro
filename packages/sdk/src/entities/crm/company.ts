import type {
  CrmRecordVisibility,
  CrmRecordVisibilityResponse,
  GetCompanyResponses,
} from '../../../generated/storage/types.gen';
import type { RichMessage } from '../../mentions';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { PropertiedEntity } from '../entity';
import { StaticImage } from '../images/image';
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
import { entitySearch } from '../search/options';
import { Team } from '../teams/team';
import { Contact } from './contact';

type CompanyDetail = GetCompanyResponses[200];

/** A CRM company: an organization the team has interacted with. */
export class Company extends PropertiedEntity<CompanyDetail> {
  /**
   * A shared message thread scoped to this resource.
   *
   * @readonly
   */
  messageThreadById(id: string): MessageThread {
    return MessageThread.byId(
      this.client,
      { type: 'crm_company', entity: this },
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
      { type: 'crm_company', entity: this },
      (record) =>
        DiscussionComment.from(
          this.client,
          { type: 'crm_company', id: this.id },
          record,
        ),
      selection,
    );
  }

  /** Favorites identify CRM companies as `crm_company`. */
  readonly entityType = 'crm_company';

  /**
   * The properties service identifies CRM companies as `COMPANY`. A company
   * takes the team's custom properties; a deal's Stage, Owner and Revenue
   * live on pipeline entries. Uncopied legacy values remain readable but
   * frozen; archived values are copied only when the company is restored.
   */
  protected readonly propertyEntityType = 'COMPANY';

  protected async fetch(): Promise<CompanyDetail> {
    return unwrap(
      await this.client.storage.getCompany({
        path: { company_id: this.id },
      }),
    );
  }

  /** Company handle by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Company {
    return new Company(client, id);
  }

  /** Company from an API record (pre-seeded, no fetch). */
  static from(client: MacroClient, data: CompanyDetail): Company {
    return new Company(client, data.id, data);
  }

  /** The company's display name, if resolved. */
  readonly name = this.field('name');

  /** The company's display description, if any. */
  readonly description = this.field('description');

  /** Effective logo URL, if available. */
  readonly logoUrl = this.field('iconUrl');

  /** Uploaded override; undefined for automatic. */
  readonly customLogo = this.mappedField('customLogoFileId', (id) =>
    id ? StaticImage.byId(this.client, id) : undefined,
  );

  /** Whether the company is hidden from CRM listings. */
  readonly hidden = this.field('hidden');

  /** Whether email sync is enabled for this company. */
  readonly emailSync = this.field('emailSync');

  /** The team that owns this company. */
  readonly team = this.mappedField('teamId', (id) =>
    Team.byId(this.client, id),
  );

  /** When the company was first created in the CRM. */
  readonly createdAt = this.field('createdAt');

  /** When the company was last updated. */
  readonly updatedAt = this.field('updatedAt');

  /**
   * Primary domain, if any.
   *
   * @readonly
   */
  async domain(): Promise<string | undefined> {
    const { domains } = await this.detail.get();
    return domains[0]?.domain;
  }

  /**
   * Domains, primary first.
   *
   * @readonly
   */
  async domains(): Promise<string[]> {
    const { domains } = await this.detail.get();
    return domains.map((d) => d.domain);
  }

  /**
   * Contacts (hidden omitted for non-admins).
   *
   * @readonly
   */
  async contacts(): Promise<Contact[]> {
    const records = unwrap(
      await this.client.storage.listCompanyContacts({
        path: { company_id: this.id },
      }),
    );
    return records.map((r) => Contact.from(this.client, r));
  }

  /** Search CRM companies by name/domain, most relevant first, auto-paginated; `maxItems` caps the total. */
  static search = entitySearch({
    filters: { crm_company_filters: {} },
    type: 'company',
    includeCrm: true,
    make: (client, hit) => new Company(client, hit.id),
  });

  /**
   * Hide company, email sync, and contacts. Reversible with {@link unhide}.
   *
   * @write
   * @idempotent
   */
  async hide(): Promise<void> {
    await this.setHidden(true);
  }

  /**
   * Restore company and contacts.
   * Email sync resumes unless a company domain is blocked for the team;
   * earlier mail is gathered using existing personal email-sharing consent.
   *
   * @write
   * @idempotent
   */
  async unhide(): Promise<void> {
    await this.setHidden(false);
  }

  private async setHidden(hidden: boolean): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCompanyHidden({
        path: { company_id: this.id },
        body: { hidden },
      }),
    );
  }

  /**
   * Toggle email sync. Rejects with 409
   * when enabling on a hidden company — {@link unhide} first.
   *
   * @write
   * @idempotent
   */
  async setEmailSync(enabled: boolean): Promise<void> {
    await this.mutate((c) =>
      c.storage.setEmailSync({
        path: { company_id: this.id },
        body: { email_sync: enabled },
      }),
    );
  }

  /**
   * Rename company for current team.
   *
   * @write
   * @idempotent
   */
  async rename(name: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmCompanyName({
        path: { company_id: this.id },
        body: { name },
      }),
    );
  }

  /**
   * Set logo from a PNG/JPEG/GIF/WebP (<= 2 MiB) you uploaded via `macro.images.upload()`.
   *
   * Replaces the automatic domain logo for the whole team.
   * @write
   */
  async setLogo(image: StaticImage): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmCompanyLogo({
        path: { company_id: this.id },
        body: { source: 'file', fileId: image.id },
      }),
    );
  }

  /**
   * Import a public PNG/JPEG/GIF/WebP logo (<= 2 MiB).
   *
   * Copies the image into Macro; available in MCP and code mode without local file access.
   * Refused (403) to a scoped run, such as a background run that sends nothing or an
   * artifact page, since the server would fetch a URL it chose; upload and use `setLogo` there.
   * @write
   * @openworld
   */
  async setLogoFromUrl(url: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmCompanyLogo({
        path: { company_id: this.id },
        body: { source: 'public_url', url },
      }),
    );
  }

  /** Use the domain logo.
   * @write
   * @idempotent
   */
  async resetLogo(): Promise<void> {
    await this.mutate((c) =>
      c.storage.setCrmCompanyLogo({
        path: { company_id: this.id },
        body: { source: 'automatic' },
      }),
    );
  }

  /**
   * Whether the company is private or shared with the team, whether you may
   * change it at all (`authoring`), and if so whether you could make it private
   * (`eligibility`).
   *
   * @internal
   * @readonly
   */
  async visibility(): Promise<CrmRecordVisibilityResponse> {
    return unwrap(
      await this.client.storage.getCrmCompanyVisibility({
        path: { company_id: this.id },
      }),
    );
  }

  /**
   * Make the company private to you, or share it with the team again. Only
   * whoever added it, or whose email alone found it, may make it private
   * (409 with the reason otherwise); only its owner may share it again. Its people follow it.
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
      await this.client.storage.setCrmCompanyVisibility({
        path: { company_id: this.id },
        body: { visibility: to },
      }),
    );
  }

  /**
   * Add a domain.
   *
   * Mail and new contacts from it are then filed under this company instead of
   * a separate one (a school's `.edu` and `.com`, say). The company keeps its
   * name and primary domain; contacts already filed elsewhere stay where they
   * are. Rejects a personal email provider (400) and a domain another company
   * of the team tracks (409, naming that company when the caller can see it).
   *
   * @write
   * @idempotent
   */
  async addDomain(domain: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.addCrmCompanyDomain({
        path: { company_id: this.id },
        body: { domain },
      }),
    );
  }

  /**
   * Remove a domain.
   *
   * Contacts and mail stay; later mail from the domain is filed as it was
   * before it was added. The domain the company is named after stays until the
   * company is {@link rename}d, and only a team admin can remove a domain while
   * email sync is off.
   *
   * @destructive
   * @idempotent
   */
  async removeDomain(domain: string): Promise<void> {
    await this.mutate((c) =>
      c.storage.removeCrmCompanyDomain({
        path: { company_id: this.id },
        body: { domain },
      }),
    );
  }

  /**
   * Create a contact.
   *
   * The email is optional and need not match the company's domains, so personal
   * addresses work too; omitting it adds the contact by name alone.
   *
   * @write
   */
  async createContact(opts: {
    email?: string;
    name: string;
  }): Promise<Contact> {
    const contact = await this.mutate((c) =>
      c.storage.createCrmContact({
        path: { company_id: this.id },
        body: opts,
      }),
    );
    return Contact.from(this.client, contact);
  }

  /** The CRM record this company's discussions hang off. */
  private get commentParent(): DiscussionParent {
    return { type: 'crm_company', id: this.id };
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
