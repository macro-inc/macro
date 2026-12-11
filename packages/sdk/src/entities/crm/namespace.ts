import type {
  CreateCrmCompanyRequest,
  CreateCrmTeamContactRequest,
  CrmStagesResponse,
  CrmTeamSettingsResponse,
  PipelineSharing,
  ReplaceCrmStagesRequest,
  UpdateCrmTeamSettingsRequest,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { CrmEmailPrivacyNamespace } from '../crm-email-privacy/email-privacy';
import {
  CrmSharedMailboxNamespace,
  CrmTrashNamespace,
} from '../crm-mailbox-removal/mailbox-removal';
import { CrmMergeNamespace } from '../crm-merges/merges';
import type { Document } from '../documents/document';
import type { SearchOpts } from '../search/options';
import { Team } from '../teams/team';
import { Company } from './company';
import { Contact } from './contact';
import { CrmPipeline } from './pipeline';
import { type CompanyImport, pipelineImport } from './pipeline-entry';
import { PipelineNamespace } from './pipelines';

/**
 * @routing Use when working with CRM records and pipelines; not generic databases or email contribution.
 *
 * @agent
 * ## How CRM pipelines work
 *
 * A pipeline is a board of deals. Each entry tracks one CRM company or contact and has its own fields: usually Stage, Owner and Revenue, plus any the team added. "Deal", "opportunity", "lead", "the pipeline", "move Acme to Negotiation" and "who's in Demo" all refer to pipeline entries. A pipeline is not a Macro database: work with it through the CRM pipeline methods, never database queries or SQL.
 *
 * Create a pipeline with its stages and fields in one `crm.pipelines.create` call. Work with entries by name through the pipeline's own methods: `find` (filters by field name and stage label, with per-stage counts and number totals such as Revenue), `addRecords`, `updateEntries` (a stage by its label, a person as `'me'`), `removeRecords`, and `edit` for fields and stage options. `importCsv` / `exportCsv` move entries through CSV, and `crm.importCompaniesCsv` loads a companies list. `crm.pipelines.entriesFor` and `searchEntries` find a company's deals across pipelines. Reach for `applyOps` and column ids only for what these cannot express.
 *
 * **Links.** After you create, rename or share a pipeline, return its `webUrl()` and `toMention().tag` and point the user to it in your reply: in Macro with the chip, over MCP with the URL. Both open the pipeline in Customers, where its entries are; a company's page lists only entries that track that company. An entry's `webUrl()` opens its company or contact on the pipeline.
 *
 * Find a company before creating one: `crm.companyByDomain` by its domain, `crm.searchCompanies` by its name. Create it only when neither finds it; `createCompany` refuses a domain the team already tracks.
 *
 * An organization that mails from several domains (a school's `.edu` and `.com`) is one company: add each further domain to it with `company.addDomain` instead of creating a company for it, and `removeDomain` one added by mistake. `addDomain` refuses a domain another company of the team already tracks.
 *
 * A company's deals live on pipeline entries; `crm.pipelines.entriesFor` finds them. Its `properties()` retain uncopied legacy Stage, Owner and Revenue as read-only values. Archived values remain private until restore copies them; copied values are omitted.
 *
 * Link a task to the company or contact it is for with `tasks.create({ customer })` or `task.setCustomer(record)`: they set the task's built-in Companies and Contacts properties, and a contact also sets its company. Never create a `Contact`, `Company` or `Customer` property to link one; `properties.create` refuses those names.
 *
 * Companies and contacts both take the team's custom properties, such as a phone number: create the definition once with `properties.create` (scope `team`), then call `setProperty` on each company or contact and read them back with `properties()`. A person's LinkedIn profile is the contact's own field, not a property: read it with `contact.linkedinUrl()` and set it with `contact.setLinkedinUrl(url)`. So is their role at the company: read it with `contact.role()` and set it with `contact.setRole(role)`.
 */
export class CrmNamespace {
  /** Your email contribution. */
  readonly emailPrivacy: CrmEmailPrivacyNamespace;

  /** Merging duplicate companies into one. */
  readonly merges: CrmMergeNamespace;

  /** Pipelines, their records and sharing settings. */
  readonly pipelines: PipelineNamespace;

  /** Mailboxes that share with CRM, and removing what one added. */
  readonly sharedMailboxes: CrmSharedMailboxNamespace;

  /** Deleting companies and people, and what deletions and mailbox removals took out of CRM, kept 30 days. */
  readonly trash: CrmTrashNamespace;

  constructor(private readonly client: MacroClient) {
    this.pipelines = new PipelineNamespace(client);
    this.emailPrivacy = new CrmEmailPrivacyNamespace(client);
    this.merges = new CrmMergeNamespace(client);
    this.sharedMailboxes = new CrmSharedMailboxNamespace(client);
    this.trash = new CrmTrashNamespace(client);
  }

  /**
   * The caller's CRM access, including when denied.
   * Existing handles do not bypass the server's current permission checks.
   *
   * @readonly
   */
  async access(): Promise<{ team?: Team; allowed: boolean }> {
    const access = unwrap(await this.client.storage.getCrmMemberAccess());
    return {
      team: access.team_id ? Team.byId(this.client, access.team_id) : undefined,
      allowed: access.allowed,
    };
  }

  /**
   * Company handle by id.
   *
   * @readonly
   */
  companyById(id: string): Company {
    return Company.byId(this.client, id);
  }

  /**
   * Contact handle by id.
   *
   * @readonly
   */
  contactById(id: string): Contact {
    return Contact.byId(this.client, id);
  }

  /**
   * Resolve a visible CRM contact by email.
   * Searches the caller's current team and omits inaccessible private contacts
   * and people under private companies, including when checking ambiguity.
   *
   * @readonly
   */
  async contactByEmail(email: string): Promise<Contact | undefined> {
    const { contact } = unwrap(
      await this.client.storage.getContactByEmail({
        query: { email },
      }),
    );
    return contact ? Contact.from(this.client, contact) : undefined;
  }

  /**
   * The team's company for a domain. Exact and current, unlike
   * {@link searchCompanies}, so use it after `createCompany` reports the domain
   * is already tracked. An archived company is returned to team admins only.
   * Another member's private company is omitted even for admins and team owners;
   * its domain remains reserved and cannot be used to create another company.
   *
   * @readonly
   */
  async companyByDomain(domain: string): Promise<Company | undefined> {
    const { company } = unwrap(
      await this.client.storage.getCompanyByDomain({ query: { domain } }),
    );
    return company ? Company.from(this.client, company) : undefined;
  }

  /**
   * Search contacts by email or name, latest interaction first.
   * Searches the caller's current team; matches contain `query`,
   * case-insensitive, and an empty query lists the most recent contacts.
   *
   * @param opts.limit Maximum contacts to return (1-500, default 20).
   *
   * @readonly
   */
  async searchContacts(
    query: string,
    opts: { limit?: number } = {},
  ): Promise<Contact[]> {
    const { contacts } = unwrap(
      await this.client.storage.searchContacts({
        query: { query, limit: opts.limit },
      }),
    );
    return contacts.map((contact) => Contact.from(this.client, contact));
  }

  /**
   * Create a company for the current team. Look it up first with
   * {@link companyByDomain} or {@link searchCompanies}: a domain the team
   * already tracks is refused.
   * A private-domain conflict reveals only that the domain is reserved, without
   * returning the company or its owner.
   *
   * @write
   */
  async createCompany(opts: CreateCrmCompanyRequest): Promise<Company> {
    return Company.from(
      this.client,
      unwrap(await this.client.storage.createCrmCompany({ body: opts })),
    );
  }

  /**
   * Create a contact for the current team. The email is optional; a
   * work address links the contact to its domain's company, created if
   * missing. To choose the company, find it with {@link companyByDomain} or
   * {@link searchCompanies} and use {@link Company.createContact}.
   *
   * @write
   */
  async createContact(opts: CreateCrmTeamContactRequest): Promise<Contact> {
    return Contact.from(
      this.client,
      unwrap(await this.client.storage.createCrmTeamContact({ body: opts })),
    );
  }

  /**
   * The domains the team keeps out of email sync. The team is the caller's
   * current team.
   *
   * @readonly
   */
  async blockedDomains(): Promise<string[]> {
    return unwrap(await this.client.storage.listCrmBlockedDomains()).map(
      (blocked) => blocked.domain,
    );
  }

  /**
   * Block a domain from email sync without changing existing CRM records.
   *
   * Existing companies, contacts and their hidden states are preserved.
   * Requires a team admin or owner.
   *
   * @destructive
   * @idempotent
   * @throws When the domain equals or covers a member's connected primary
   * mailbox domain. The error preserves the server's explanation.
   */
  async blockDomain(domain: string): Promise<void> {
    unwrap(await this.client.storage.blockCrmDomain({ path: { domain } }));
  }

  /**
   * Resume eligible email sync for a domain without changing existing CRM records.
   *
   * Email sync resumes for addresses the team's personal-email and
   * generic-provider filters allow. Existing companies, contacts and their
   * hidden states are preserved. Requires a team admin or owner.
   *
   * @write
   * @idempotent
   */
  async unblockDomain(domain: string): Promise<void> {
    unwrap(await this.client.storage.unblockCrmDomain({ path: { domain } }));
  }

  /**
   * The current team's CRM settings.
   *
   * @readonly
   */
  async settings(): Promise<CrmTeamSettingsResponse> {
    return unwrap(await this.client.storage.getCrmTeamSettings());
  }

  /**
   * Partially update the team's CRM settings. The team is the caller's
   * current team.
   *
   * @write
   * @idempotent
   */
  async updateSettings(
    settings: UpdateCrmTeamSettingsRequest,
  ): Promise<CrmTeamSettingsResponse> {
    return unwrap(
      await this.client.storage.putCrmTeamSettings({ body: settings }),
    );
  }

  /**
   * The default stages for new pipelines. They are the stages the caller's
   * current team's new pipelines start with: the team's own once customized,
   * otherwise Macro's. Existing pipelines keep their own stages; change those
   * with the pipeline's `edit`.
   *
   * @readonly
   */
  async stages(): Promise<CrmStagesResponse> {
    return unwrap(await this.client.storage.getCrmTeamStages());
  }

  /**
   * Replace the default stages for new pipelines. Takes the stages the
   * caller's current team's new pipelines start with, in pipeline order; no
   * existing pipeline or company changes.
   *
   * @destructive
   * @idempotent
   */
  async setStages(stages: ReplaceCrmStagesRequest): Promise<CrmStagesResponse> {
    return unwrap(await this.client.storage.putCrmTeamStages({ body: stages }));
  }

  /**
   * Reset the default stages for new pipelines. The caller's current team's
   * new pipelines start with Macro's stages again; no existing pipeline or
   * company changes.
   *
   * @destructive
   * @idempotent
   */
  async resetStages(): Promise<void> {
    unwrap(await this.client.storage.resetCrmTeamStages());
  }

  /**
   * Create the companies a CSV lists, keyed by domain. The CSV is text or a
   * CSV document; companies the team already has are counted, not duplicated. When
   * the CSV has Stage, Owner or Revenue columns, those go on entries of
   * `pipeline` (a company pipeline), or of a new pipeline (private unless
   * `newPipeline.sharing` is `team`, named after the file unless named).
   *
   * @write
   */
  async importCompaniesCsv(
    source: string | Document,
    options: {
      pipeline?: CrmPipeline;
      newPipeline?: { name?: string; sharing?: PipelineSharing };
    } = {},
  ): Promise<CompanyImport> {
    const outcome = unwrap(
      await this.client.storage.importCrmCompaniesCsv({
        body: {
          ...(typeof source === 'string'
            ? { csv: source }
            : { documentId: source.id }),
          pipelineId: options.pipeline?.id,
          newPipeline: options.newPipeline,
        },
      }),
    );
    const { pipeline, ...counts } = outcome;
    return {
      ...counts,
      pipeline: pipeline
        ? pipelineImport(
            options.pipeline ??
              CrmPipeline.byId(this.client, pipeline.pipelineId),
            pipeline,
          )
        : undefined,
    };
  }

  /**
   * Search companies by name/domain, ranked and paged; `maxItems` caps results.
   *
   * Search CRM companies by name/domain, most relevant first, auto-paginated; `maxItems` caps the total.
   *
   * @readonly
   */
  searchCompanies(query: string, opts?: SearchOpts): AsyncGenerator<Company> {
    return Company.search(this.client, query, opts);
  }
}
