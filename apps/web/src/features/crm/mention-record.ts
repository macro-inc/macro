import { okAsync, type ResultAsync } from 'neverthrow';
import { validate as isUuid } from 'uuid';
import type { CrmRecordTarget } from './core/record';

/** What a contact chip (`<m-contact-mention>`) knows about its record. */
export type CrmContactMention = {
  contactId: string;
  emailOrDomain: string;
  isCompany: boolean;
};

/** Why a chip without a CRM id could not be looked up. */
export type CrmMentionLookupError =
  | { kind: 'crm-access-denied' }
  | { kind: 'signed-out' }
  | { kind: 'lookup-failed' };

/** Team CRM lookups, answering a record id, nothing, or a failed request. */
export type CrmMentionLookup<E> = {
  contactByEmail: (
    email: string,
    signal?: AbortSignal
  ) => ResultAsync<string | undefined, E>;
  companyByDomain: (
    domain: string,
    signal?: AbortSignal
  ) => ResultAsync<string | undefined, E>;
};

/** The record a chip names by its CRM id. */
export function crmMentionRecord(
  mention: CrmContactMention
): CrmRecordTarget | undefined {
  if (!isUuid(mention.contactId)) return;
  return {
    type: mention.isCompany ? 'company' : 'contact',
    id: mention.contactId,
  };
}

/**
 * Chips written before contacts had CRM ids carry the person's address (or
 * the company's `@domain`) in place of an id, which only a lookup resolves.
 */
export function findCrmMentionRecordByAddress<E>(
  mention: CrmContactMention,
  lookup: CrmMentionLookup<E>,
  signal?: AbortSignal
): ResultAsync<CrmRecordTarget | undefined, E> {
  const address = crmMentionAddress(mention);
  if (!address) return okAsync(undefined);
  if (mention.isCompany) {
    return lookup
      .companyByDomain(address.replace(/^@/, ''), signal)
      .map((id) => (id ? { type: 'company', id } : undefined));
  }
  return lookup
    .contactByEmail(address, signal)
    .map((id) => (id ? { type: 'contact', id } : undefined));
}

/** The chip's address, or its id when that is the address it was written with. */
export function crmMentionAddress(
  mention: CrmContactMention
): string | undefined {
  const address =
    mention.emailOrDomain.trim() ||
    (isUuid(mention.contactId) ? '' : mention.contactId.trim());
  const looksLikeOne = mention.isCompany
    ? address.includes('.')
    : address.includes('@');
  return looksLikeOne ? address : undefined;
}
