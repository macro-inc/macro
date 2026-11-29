import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type { SoupAstBody } from '@queries/soup/items';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import type { CrmRecordScope } from '../core/record';
import {
  noRecordItemsSoupInput,
  recordCallsBody,
  recordCallsSoupInput,
  recordFilesBody,
  recordFilesSoupInput,
  recordListFailure,
  recordReferencesBody,
  recordReferencesSoupInput,
} from './record-items';

describe('CRM record item queries', () => {
  it('keeps files scoped to the contact when it has no email', () => {
    const body = JSON.parse(
      JSON.stringify(
        recordFilesBody({
          type: 'contact',
          id: '00000000-0000-4000-8000-000000000001',
          emails: [],
        })
      )
    );

    expect(body.df).toEqual({
      '&': [
        { '!': { l: { dst: 'task' } } },
        {
          l: {
            crm: { contact: '00000000-0000-4000-8000-000000000001' },
          },
        },
      ],
    });
    expect(body.ef).toEqual({ l: { ThreadId: NIL_UUID } });
    expect(body.ccf).toEqual({ l: { id: NIL_UUID } });
  });

  it('keeps a company without domains scoped to its associations', () => {
    const body = recordFilesBody({
      type: 'company',
      id: '00000000-0000-4000-8000-000000000002',
      domains: [],
    });

    expect(body.df).toEqual({
      '&': [
        { '!': { l: { dst: 'task' } } },
        {
          l: { crm: { company: '00000000-0000-4000-8000-000000000002' } },
        },
      ],
    });
  });

  it('lists non-task files associated with a company or attached to emails with its domains', () => {
    const body = recordFilesBody({
      type: 'company',
      id: 'company-1',
      domains: ['acme.com', 'acme.io'],
    });

    expect(body.df).toEqual({
      '&': [
        { '!': { l: { dst: 'task' } } },
        {
          '|': [
            {
              '|': [
                { l: { crm: { company: 'company-1' } } },
                { l: { eap: { Domain: 'acme.com' } } },
              ],
            },
            { l: { eap: { Domain: 'acme.io' } } },
          ],
        },
      ],
    });
    expect(body).not.toHaveProperty('crma');
    expect(body.callf).toEqual({ l: { CallId: NIL_UUID } });
    expect(body.ef).toEqual({ l: { ThreadId: NIL_UUID } });
  });

  it('matches a contact through its association or any of its exact addresses', () => {
    const body = recordFilesBody({
      type: 'contact',
      id: 'contact-1',
      emails: ['ada@example.com', 'ada@example.org'],
      companyId: 'company-1',
    });

    expect(body.df['&'][1]).toEqual({
      '|': [
        {
          '|': [
            { l: { crm: { contact: 'contact-1' } } },
            { l: { eap: { Complete: 'ada@example.com' } } },
          ],
        },
        { l: { eap: { Complete: 'ada@example.org' } } },
      ],
    });
  });

  it('lists only calls associated with the record', () => {
    const body = recordCallsBody({
      type: 'company',
      id: 'company-1',
      domains: ['acme.com'],
    });

    expect(body).not.toHaveProperty('callf');
    expect(body).not.toHaveProperty('propf');
    expect(body.crma).toEqual({ company: 'company-1' });
    expect(body.df).toEqual({ l: { id: NIL_UUID } });
    expect(body.ef).toEqual({ l: { ThreadId: NIL_UUID } });
  });

  it('lists every associated item for references, including other CRM records', () => {
    expect(
      recordReferencesBody({
        type: 'contact',
        id: 'contact-1',
        emails: ['ada@example.com'],
        companyId: 'company-1',
      })
    ).toEqual({
      crma: { contact: 'contact-1' },
      crmf: { l: 'include' },
      emailView: 'all',
    });
  });

  it('keeps loaded rows only when a continuation page failed', () => {
    const error = new Error('CRM record not found');
    expect(recordListFailure({ error, isFetchNextPageError: false })).toEqual({
      isError: true,
      isFetchNextPageError: false,
    });
    expect(recordListFailure({ error, isFetchNextPageError: true })).toEqual({
      isError: false,
      isFetchNextPageError: true,
    });
    expect(
      recordListFailure({ error: null, isFetchNextPageError: false })
    ).toEqual({ isError: false, isFetchNextPageError: false });
  });
});

describe('CRM record item inputs', () => {
  const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
  const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);
  const PARAMS = { limit: 100, sort_method: 'updated_at' } as const;
  const rest = (body: SoupAstBody) =>
    JSON.stringify(makeGraphqlSoupInput({ params: PARAMS, body }));
  const scopeOf = (
    type: 'company' | 'contact',
    values: string[]
  ): CrmRecordScope =>
    type === 'company'
      ? { type, id: '00000000-0000-4000-8000-0000000000c1', domains: values }
      : { type, id: '00000000-0000-4000-8000-0000000000c2', emails: values };

  const expectTwins = (scope: CrmRecordScope) => {
    expect(JSON.stringify(recordFilesSoupInput(scope))).toBe(
      rest(recordFilesBody(scope))
    );
    expect(JSON.stringify(recordCallsSoupInput(scope))).toBe(
      rest(recordCallsBody(scope))
    );
    expect(JSON.stringify(recordReferencesSoupInput(scope))).toBe(
      rest(recordReferencesBody(scope))
    );
  };

  it.each([
    ['company', 20],
    ['company', 40],
    ['contact', 250],
    ['contact', 500],
  ] as const)(
    'a %s with %i participants equals the REST translation',
    (type, count) => {
      const values = Array.from({ length: count }, (_, i) =>
        type === 'company' ? `team-${i}.example.com` : `person.${i}@example.com`
      );
      expectTwins(scopeOf(type, values));
    }
  );

  it('equals the REST translation for any record', () => {
    fc.assert(
      fc.property(
        fc.constantFrom('company' as const, 'contact' as const),
        fc.array(fc.stringMatching(/^[A-Za-z0-9.@-]{1,24}$/), {
          maxLength: 80,
        }),
        (type, values) => expectTwins(scopeOf(type, values))
      ),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('matches nothing without a record', () => {
    expect(JSON.stringify(noRecordItemsSoupInput())).toBe(
      rest({
        calf: { l: { id: NIL_UUID } },
        df: { l: { id: NIL_UUID } },
        chanf: { l: { ChannelId: NIL_UUID } },
        cthf: { l: { ThreadId: NIL_UUID } },
        cf: { l: { cid: NIL_UUID } },
        pf: { l: { pid: NIL_UUID } },
        callf: { l: { CallId: NIL_UUID } },
        ccf: { l: { id: NIL_UUID } },
        fef: { l: { id: NIL_UUID } },
        ef: { l: { ThreadId: NIL_UUID } },
      })
    );
  });
});
