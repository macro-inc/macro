import type { GetCompanyResponses } from '../../../generated/storage/types.gen';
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

  /** A handle to a CRM company by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Company {
    return new Company(client, id);
  }

  /** Build a company from an API record (pre-seeded, no fetch). */
  static from(client: MacroClient, data: CompanyDetail): Company {
    return new Company(client, data.id, data);
  }

  /** The company's display name, if resolved. */
  readonly name = this.field('name');

  /** The company's display description, if any. */
  readonly description = this.field('description');

  /** The effective custom or automatic company logo URL, if available. */
  readonly logoUrl = this.field('iconUrl');

  /** The uploaded override, absent when using the automatic domain logo. */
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
   * The company's primary domain (e.g. `acme.com`), if any.
   *
   * @readonly
   */
  async domain(): Promise<string | undefined> {
    const { domains } = await this.detail.get();
    return domains[0]?.domain;
  }

  /**
   * All domains associated with the company, primary first.
   *
   * @readonly
   */
  async domains(): Promise<string[]> {
    const { domains } = await this.detail.get();
    return domains.map((d) => d.domain);
  }

  /**
   * The contacts attached to this company (hidden ones filtered for non-admins).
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
   * Hide the company from CRM listings: disables email sync and soft-hides
   * its contacts. Reversible with {@link unhide}.
   *
   * @write
   * @idempotent
   */
  async hide(): Promise<void> {
    await this.setHidden(true);
  }

  /**
   * Un-hide the company, restoring it and its contacts to CRM listings.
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
   * Enable or disable team-wide email sync for this company. Rejects with 409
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
   * Rename the company for the caller's current team.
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
   * Use a PNG, JPEG, GIF or WebP uploaded by you with macro.images.upload().
   * The custom image replaces the automatic domain logo for the whole team.
   * @write
   * @idempotent
   */
  async setLogo(image: StaticImage): Promise<void> {
    // Like the app's channel-picture flow, wait for static storage's upload acknowledgement.
    for (let attempt = 0; attempt < 90; attempt++) {
      const metadata = unwrap(
        await this.client.staticFiles.handleGetMetadata({
          path: { file_id: image.id },
        }),
      );
      if (metadata.is_uploaded) {
        await this.mutate((c) =>
          c.storage.setCrmCompanyLogo({
            path: { company_id: this.id },
            body: { source: 'file', fileId: image.id },
          }),
        );
        return;
      }
      if (attempt < 89)
        await new Promise((resolve) => setTimeout(resolve, 500));
    }
    throw new Error('Logo upload confirmation timed out');
  }

  /**
   * Copy a public PNG, JPEG, GIF or WebP image (at most 2 MiB) into Macro and use it as this company's logo.
   * Available in MCP and code mode; the server fetches the image, so no local file access is needed.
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

  /** Restore the automatic logo resolved from the company's primary domain.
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
   * Add another domain the organization uses. Mail and new contacts from it
   * are then filed under this company instead of a separate one (a school's
   * `.edu` and `.com`, say). The company keeps its name and primary domain;
   * contacts already filed elsewhere stay where they are. Rejects a personal
   * email provider (400) and a domain another company of the team tracks
   * (409, naming that company when the caller can see it).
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
   * Remove one of the company's domains. Contacts and mail stay; later mail
   * from the domain is filed as it was before it was added. The domain
   * the company is named after stays until the company is {@link rename}d,
   * and only a team admin can remove a domain while email sync is off.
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
   * Create a contact under this company. The email is optional and need not
   * match the company's domains, so personal addresses work too; omitting it
   * adds the contact by name alone.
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
   * The comment threads on this company, newest thread first.
   *
   * @readonly
   */
  async comments(): Promise<DiscussionThread[]> {
    return listDiscussionThreads(this.client, this.commentParent);
  }

  /**
   * Add a comment. Starts a new thread, or replies to an existing one when
   * `threadId` (the thread's root comment id) is given.
   *
   * @param body - Plain text, or a rich body composed with {@link msg}.
   *
   * @write
   */
  async comment(
    body: string | RichMessage,
    opts?: { threadId?: string },
  ): Promise<DiscussionComment> {
    return postDiscussionComment(this.client, this.commentParent, body, opts);
  }

  /**
   * A handle to one of this company's comments by id.
   *
   * @readonly
   */
  commentById(id: string): DiscussionComment {
    return DiscussionComment.byId(this.client, this.commentParent, id);
  }
}
