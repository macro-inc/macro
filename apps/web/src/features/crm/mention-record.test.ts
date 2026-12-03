import { describe, expect, it } from 'vitest';
import {
  type CrmMentionLookup,
  crmMentionRecord,
  findCrmMentionRecordByAddress,
} from './mention-record';

const id = '01a239bd-1c42-7baf-8000-000000000001';

function lookups(found: { contact?: string; company?: string } = {}) {
  const asked: string[] = [];
  const lookup: CrmMentionLookup = {
    contactByEmail: async (email) => {
      asked.push(`email:${email}`);
      return found.contact;
    },
    companyByDomain: async (domain) => {
      asked.push(`domain:${domain}`);
      return found.company;
    },
  };
  return { lookup, asked };
}

describe('contact chip records', () => {
  it('names a company by its CRM id', () => {
    expect(
      crmMentionRecord({
        contactId: id,
        emailOrDomain: '@acme.example',
        isCompany: true,
      })
    ).toEqual({ type: 'company', id });
  });

  it('finds a company written before CRM ids by its domain', async () => {
    const { lookup, asked } = lookups({ company: id });
    const mention = {
      contactId: '@acme.example',
      emailOrDomain: '@acme.example',
      isCompany: true,
    };
    expect(crmMentionRecord(mention)).toBeUndefined();
    await expect(
      findCrmMentionRecordByAddress(mention, lookup)
    ).resolves.toEqual({ type: 'company', id });
    expect(asked).toEqual(['domain:acme.example']);
  });

  it('finds nothing for an address no record has', async () => {
    const { lookup, asked } = lookups();
    await expect(
      findCrmMentionRecordByAddress(
        {
          contactId: 'pat@example.com',
          emailOrDomain: 'pat@example.com',
          isCompany: false,
        },
        lookup
      )
    ).resolves.toBeUndefined();
    expect(asked).toEqual(['email:pat@example.com']);
  });
});
