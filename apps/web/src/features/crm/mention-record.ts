import { validate as isUuid } from 'uuid';
import type { CrmRecordTarget } from './core/record';

/** What a contact chip (`<m-contact-mention>`) knows about its record. */
export type CrmContactMention = {
  contactId: string;
  emailOrDomain: string;
  isCompany: boolean;
};

/** Team CRM lookups, answering a record id or nothing. */
export type CrmMentionLookup = {
  contactByEmail: (email: string) => Promise<string | undefined>;
  companyByDomain: (domain: string) => Promise<string | undefined>;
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
export async function findCrmMentionRecordByAddress(
  mention: CrmContactMention,
  lookup: CrmMentionLookup
): Promise<CrmRecordTarget | undefined> {
  const address = mention.emailOrDomain.trim();
  if (!address) return;
  if (mention.isCompany) {
    const id = await lookup.companyByDomain(address.replace(/^@/, ''));
    return id ? { type: 'company', id } : undefined;
  }
  const id = await lookup.contactByEmail(address);
  return id ? { type: 'contact', id } : undefined;
}
