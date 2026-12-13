import type {
  MergeOutcome,
  MergePreview,
  SharingRulesChoice,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Company } from '../crm/company';
import { Contact } from '../crm/contact';
import { forgetCachedDetail } from '../entity';

/**
 * A merge's review: the record that stays and the ones merged into it, what
 * moves, the values that differ and which are kept, what email sync does, how
 * many teammates' email sharing names a merged record, and anything that
 * blocks the merge. `revision` binds a commit to it.
 */
export type CrmMergePreview = MergePreview;

/** A committed merge. The merged records' ids open the one that stays. */
export type CrmMergeOutcome = MergeOutcome;

/** The companies a merge names. */
export type CrmCompanies = {
  /** The company that stays; its name, domains and values win. */
  survivor: Company;
  /** The companies merged into it and deleted, at most ten. */
  sources: Company[];
};

/** The companies a merge review names. */
export type CrmCompanyMerge = CrmCompanies & {
  /**
   * Whom groups of people sharing an address keep: one contact from each
   * group of the review's `peopleMerges`. A group left out keeps its
   * default: someone not archived, under the company that stays when the
   * group has someone there, else under the first merged company, in the
   * order named, that has someone in the group.
   */
  keepPeople?: Contact[];
};

/**
 * One group of the review's `peopleMerges`, whole, merged into one person in
 * the same merge. Its people are linked by addresses they share; two of them
 * need not share one.
 */
export type CrmPeopleMerge = {
  /** The person kept: the group's `keep` in the review. */
  survivor: Contact;
  /** Everyone else in the group. */
  sources: Contact[];
  /**
   * Teammates' email sharing that names a person merged away: `keep` (the
   * default) or `stop`.
   */
  sharingRules?: SharingRulesChoice;
};

/** A reviewed merge to commit. */
export type CrmCompanyMergeCommit = CrmCompanies & {
  /**
   * One per group of the review's `peopleMerges`, which resolves its
   * `same_address_people` block: build them with `peopleMerges(review)`.
   */
  people?: CrmPeopleMerge[];
  /** The revision `previewCompanies` returned. */
  revision: string;
  /**
   * One UUID per merge, reused only to retry the same one: a retry returns
   * the first result. Left out, it comes from `revision`, so committing the
   * same review again after a lost response returns that result too.
   */
  requestKey?: string;
  /**
   * Teammates' email sharing that names a merged company: `keep` (the
   * default) shares exactly the same mail, `stop` stops sharing it.
   */
  sharingRules?: SharingRulesChoice;
};

/** The people (contacts) a merge names. */
export type CrmContactMerge = {
  /** The contact that stays; its name, company, primary address and values win. */
  survivor: Contact;
  /** The contacts merged into it and deleted, at most ten. */
  sources: Contact[];
};

/** A reviewed contact merge to commit. */
export type CrmContactMergeCommit = CrmContactMerge & {
  /** The revision `previewContacts` returned. */
  revision: string;
  /**
   * One UUID per merge, reused only to retry the same one: a retry returns
   * the first result. Left out, it comes from `revision`, so committing the
   * same review again after a lost response returns that result too.
   */
  requestKey?: string;
  /**
   * Teammates' email sharing that names a merged contact: `keep` (the
   * default) shares exactly the same mail, `stop` stops sharing it.
   */
  sharingRules?: SharingRulesChoice;
};

/** A request key that is the same for every commit of one review. */
function reviewKey(revision: string): string {
  const hex = revision.toLowerCase();
  if (!/^[0-9a-f]{32,}$/.test(hex)) return crypto.randomUUID();
  return [
    hex.slice(0, 8),
    hex.slice(8, 12),
    hex.slice(12, 16),
    hex.slice(16, 20),
    hex.slice(20, 32),
  ].join('-');
}

/**
 * Merging duplicate CRM companies, or duplicate people, into one.
 *
 * @routing Use when folding duplicate CRM companies or people (contacts) into the one that stays; not adding another domain or address to a record or editing its fields.
 *
 * @agent
 * ## Merging companies
 *
 * One organization sometimes shows up as several companies, one per domain it mails from. Review the merge with `crm.merges.previewCompanies`, show the user what moves, the values that differ (the company that stays keeps its own) and anything that blocks it, then commit that review with `mergeCompanies` and its `revision`. A merge can't be undone: commit only after the user confirmed the review. People, domains, pipeline entries, references, discussions, favorites and lists move to the company that stays, and the merged companies' ids keep opening it. Only team admins and owners can merge. A refusal's `code` says why: `merge_preview_stale` means something changed since the review, so preview again; `merge_availability_unknown` means merging's availability couldn't be checked, so send the same call again. When a teammate's email sharing names a merged company, `keep` (the default) shares exactly the same mail and `stop` stops sharing it; the review says only how many teammates it affects.
 *
 * ## People who share an address
 *
 * When people under different companies share an email address, the review's `blocked` says `same_address_people` and its `peopleMerges` lists them in groups, each with the person kept (`keep`) and what that people merge does. That block is resolved by passing `people` to `mergeCompanies`, one entry per group (`crm.merges.peopleMerges(review)` builds them), which merges each group into one person in the same merge. Show the user the groups with the review. To keep someone else, review again with `keepPeople`. Never delete or edit anyone's addresses to get past the block. A group with an archived person or more than 11 people, or more groups than one merge takes (`tooManyGroups`, which lists no groups), stays blocked: restore the person first; merging fewer companies at a time may bring a merge within the limits.
 *
 * ## Merging people
 *
 * One person sometimes shows up as several contacts, one per address they mail from. Merge them the same way with `crm.merges.previewContacts` and `mergeContacts`. The contact that stays keeps its name, company, primary address and values; the others' addresses and mailboxes join it, and their pipeline entries, references, discussions and favorites move to it. People merged from another company leave it, and the review lists them in `leavingPeople`. A contact that stays under a company can't take, as its primary address, a leaving person's work address on another domain than its company's, because it has none of its own, or its primary is one they hold as a further address or as their own primary on their company's domain: email sync would file that person under their company again, so the review is blocked (`merge_conflict` with `different_companies`, listing them). Keep one of them instead.
 */
export class CrmMergeNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Review merging companies into the one that stays, without changing
   * anything.
   *
   * @experimental enable-crm-merge
   * @readonly
   */
  async previewCompanies(merge: CrmCompanyMerge): Promise<CrmMergePreview> {
    const keepPeople = merge.keepPeople?.map((person) => person.id) ?? [];
    return unwrap(
      await this.client.storage.previewCrmMerge({
        body: {
          recordType: 'company',
          survivorId: merge.survivor.id,
          sourceIds: merge.sources.map((source) => source.id),
          ...(keepPeople.length > 0 ? { keepPeople } : {}),
        },
      }),
    );
  }

  /**
   * The people merges that resolve a company review's `same_address_people`
   * block: one per group of its `peopleMerges`, each keeping the group's
   * `keep`, to pass as `people` to `mergeCompanies`.
   *
   * @mcp-exclude builds `mergeCompanies` input from a review; sends no request
   */
  peopleMerges(
    review: CrmMergePreview,
    sharingRules?: SharingRulesChoice,
  ): CrmPeopleMerge[] {
    return (review.peopleMerges?.groups ?? []).map((group) => ({
      survivor: Contact.byId(this.client, group.keep),
      sources: group.people
        .filter((person) => person.contactId !== group.keep)
        .map((person) => Contact.byId(this.client, person.contactId)),
      sharingRules,
    }));
  }

  /**
   * After the user confirms the `previewCompanies` review, merge those
   * companies into the one that stays, exactly as reviewed, with `people`
   * when the review listed `peopleMerges`. It can't be undone.
   *
   * @experimental enable-crm-merge
   * @destructive
   * @idempotent
   */
  async mergeCompanies(merge: CrmCompanyMergeCommit): Promise<CrmMergeOutcome> {
    const people = merge.people ?? [];
    const outcome = unwrap(
      await this.client.storage.commitCrmMerge({
        body: {
          recordType: 'company',
          survivorId: merge.survivor.id,
          sourceIds: merge.sources.map((source) => source.id),
          revision: merge.revision,
          requestKey: merge.requestKey ?? reviewKey(merge.revision),
          sharingRules: merge.sharingRules,
          // Only a server that lists people's groups takes the field.
          ...(people.length > 0
            ? {
                people: people.map((group) => ({
                  survivorId: group.survivor.id,
                  sourceIds: group.sources.map((source) => source.id),
                  sharingRules: group.sharingRules,
                })),
              }
            : {}),
        },
      }),
    );
    forgetCachedDetail([
      merge.survivor,
      ...merge.sources,
      ...people.flatMap((group) => [group.survivor, ...group.sources]),
    ]);
    return outcome;
  }

  /**
   * Review merging people (contacts) into the one that stays, without
   * changing anything.
   *
   * @experimental enable-crm-merge
   * @readonly
   */
  async previewContacts(merge: CrmContactMerge): Promise<CrmMergePreview> {
    return unwrap(
      await this.client.storage.previewCrmMerge({
        body: {
          recordType: 'contact',
          survivorId: merge.survivor.id,
          sourceIds: merge.sources.map((source) => source.id),
        },
      }),
    );
  }

  /**
   * After the user confirms the `previewContacts` review, merge those people
   * (contacts) into the one that stays, exactly as reviewed. It can't be
   * undone.
   *
   * @experimental enable-crm-merge
   * @destructive
   * @idempotent
   */
  async mergeContacts(merge: CrmContactMergeCommit): Promise<CrmMergeOutcome> {
    const outcome = unwrap(
      await this.client.storage.commitCrmMerge({
        body: {
          recordType: 'contact',
          survivorId: merge.survivor.id,
          sourceIds: merge.sources.map((source) => source.id),
          revision: merge.revision,
          requestKey: merge.requestKey ?? reviewKey(merge.revision),
          sharingRules: merge.sharingRules,
        },
      }),
    );
    forgetCachedDetail([merge.survivor, ...merge.sources]);
    return outcome;
  }
}
