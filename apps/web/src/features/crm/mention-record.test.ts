import { ok } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import { findCrmMentionRecord } from './mention-record';

const id = '01a239bd-1c42-7baf-8000-000000000001';

function lookups(found: { contact?: string; company?: string } = {}) {
  const asked: string[] = [];
  const storage = {
    getContactByEmail: async ({ email }: { email: string }) => {
      asked.push(`email:${email}`);
      return ok({ contact: found.contact ? { id: found.contact } : null });
    },
    getCompanyByDomain: async ({ domain }: { domain: string }) => {
      asked.push(`domain:${domain}`);
      return ok({ company: found.company ? { id: found.company } : null });
    },
  } as unknown as Parameters<typeof findCrmMentionRecord>[1];
  return { storage, asked };
}

describe('findCrmMentionRecord', () => {
  it('opens a chip by its CRM id without a lookup', async () => {
    const { storage, asked } = lookups();
    await expect(
      findCrmMentionRecord(
        { contactId: id, emailOrDomain: '@acme.example', isCompany: true },
        storage
      )
    ).resolves.toEqual({ type: 'company', id });
    expect(asked).toEqual([]);
  });

  it('finds a company written before CRM ids by its domain', async () => {
    const { storage, asked } = lookups({ company: id });
    await expect(
      findCrmMentionRecord(
        {
          contactId: '@acme.example',
          emailOrDomain: '@acme.example',
          isCompany: true,
        },
        storage
      )
    ).resolves.toEqual({ type: 'company', id });
    expect(asked).toEqual(['domain:acme.example']);
  });

  it('finds nothing for an address no record has', async () => {
    const { storage, asked } = lookups();
    await expect(
      findCrmMentionRecord(
        {
          contactId: 'pat@example.com',
          emailOrDomain: 'pat@example.com',
          isCompany: false,
        },
        storage
      )
    ).resolves.toBeUndefined();
    expect(asked).toEqual(['email:pat@example.com']);
  });
});
