import { errAsync, okAsync } from 'neverthrow';
import { describe, expect, it } from 'vitest';
import {
  type CrmMentionLookup,
  crmMentionRecord,
  findCrmMentionRecordByAddress,
} from './mention-record';
import { crmKeys } from './queries/keys';
import { companyMentionQueryOptions } from './queries/mention-lookup';

const id = '01a239bd-1c42-7baf-8000-000000000001';

function lookups(
  found: { contact?: string; company?: string; fails?: boolean } = {}
) {
  const asked: string[] = [];
  const answer = (value: string | undefined) =>
    found.fails ? errAsync('offline') : okAsync(value);
  const lookup: CrmMentionLookup<string> = {
    contactByEmail: (email) => {
      asked.push(`email:${email}`);
      return answer(found.contact);
    },
    companyByDomain: (domain) => {
      asked.push(`domain:${domain}`);
      return answer(found.company);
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
    const found = await findCrmMentionRecordByAddress(mention, lookup);
    expect(found._unsafeUnwrap()).toEqual({ type: 'company', id });
    expect(asked).toEqual(['domain:acme.example']);
  });

  it('reads the address from the id when the chip has none of its own', async () => {
    const { lookup, asked } = lookups({ contact: id });
    const found = await findCrmMentionRecordByAddress(
      { contactId: 'pat@example.com', emailOrDomain: '', isCompany: false },
      lookup
    );
    expect(found._unsafeUnwrap()).toEqual({ type: 'contact', id });
    expect(asked).toEqual(['email:pat@example.com']);
  });

  it('finds nothing for an address no record has', async () => {
    const { lookup, asked } = lookups();
    const found = await findCrmMentionRecordByAddress(
      {
        contactId: 'pat@example.com',
        emailOrDomain: 'pat@example.com',
        isCompany: false,
      },
      lookup
    );
    expect(found._unsafeUnwrap()).toBeUndefined();
    expect(asked).toEqual(['email:pat@example.com']);
  });

  it('asks nothing for a chip with no address', async () => {
    const { lookup, asked } = lookups({ contact: id });
    const found = await findCrmMentionRecordByAddress(
      { contactId: 'person', emailOrDomain: 'Pat Lee', isCompany: false },
      lookup
    );
    expect(found._unsafeUnwrap()).toBeUndefined();
    expect(asked).toEqual([]);
  });

  it('reports a lookup that fails', async () => {
    const { lookup } = lookups({ fails: true });
    const found = await findCrmMentionRecordByAddress(
      {
        contactId: 'pat@example.com',
        emailOrDomain: 'pat@example.com',
        isCompany: false,
      },
      lookup
    );
    expect(found._unsafeUnwrapErr()).toBe('offline');
  });

  it('configures legacy company mention query options without adapter wiring', async () => {
    const options = companyMentionQueryOptions({
      account: 'macro|user@example.com',
      domain: 'acme.example',
      enabled: true,
      isAllowed: () => true,
      lookup: () => okAsync({ type: 'company', id }),
    });
    expect(options.queryKey).toEqual(
      crmKeys.companyByDomain('macro|user@example.com', 'acme.example').queryKey
    );
    expect(options.enabled).toBe(true);
    expect(options.retry).toBe(false);
    const controller = new AbortController();
    expect(typeof options.queryFn).toBe('function');
    if (typeof options.queryFn !== 'function')
      throw new Error('expected queryFn');
    const resolved = await options.queryFn({
      queryKey: options.queryKey,
      signal: controller.signal,
      meta: undefined,
      client: {} as never,
    });
    expect(resolved).toBe(id);

    const denied = companyMentionQueryOptions({
      account: 'macro|user@example.com',
      domain: 'acme.example',
      enabled: true,
      isAllowed: () => false,
      lookup: () => okAsync({ type: 'company', id }),
    });
    expect(typeof denied.queryFn).toBe('function');
    if (typeof denied.queryFn !== 'function')
      throw new Error('expected queryFn');
    expect(
      await denied.queryFn({
        queryKey: denied.queryKey,
        signal: controller.signal,
        meta: undefined,
        client: {} as never,
      })
    ).toBeNull();
  });
});
