import { NIL_UUID } from '@app/features/next-soup/filters/filter-store';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import type { useSoupItemsQuery } from '@queries/soup/items';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { CrmRecordScope } from '../core/record';
import { crmRecordCases } from './crm-input-cases.fixtures';
import {
  noRecordItemsSoupInput,
  recordCallsSoupInput,
  recordFilesSoupInput,
  recordListFailure,
  recordReferencesSoupInput,
  useRecordFilesQuery,
} from './record-items';

type Tree = Record<string, unknown>;
const lit = (literal: Record<string, unknown>): Tree => ({ literal });
const and = (left: Tree, right: Tree): Tree => ({ and: { left, right } });
const or = (...trees: Tree[]) =>
  trees.reduce((left, right) => ({ or: { left, right } }));
const NOT_TASK = { not: lit({ subType: 'TASK' }) };

describe('CRM record item queries', () => {
  it('sends the first page and input key each record list sent before', () => {
    const cases = Object.entries(crmRecordCases());
    expect(cases.length).toBe(8);
    for (const [name, scope] of cases) {
      expect(firstPageRecord(recordFilesSoupInput(scope)), name).toEqual(
        recordedFirstPage(`${name}.files`)
      );
      expect(firstPageRecord(recordCallsSoupInput(scope)), name).toEqual(
        recordedFirstPage(`${name}.calls`)
      );
      expect(firstPageRecord(recordReferencesSoupInput(scope)), name).toEqual(
        recordedFirstPage(`${name}.references`)
      );
    }
    expect(firstPageRecord(noRecordItemsSoupInput())).toEqual(
      recordedFirstPage('crm.record.none')
    );
  });

  it('keeps files scoped to the contact when it has no email', () => {
    const { filters } = recordFilesSoupInput({
      type: 'contact',
      id: '00000000-0000-4000-8000-000000000001',
      emails: [],
    });

    expect(filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        lit({
          crmAssociated: { contact: '00000000-0000-4000-8000-000000000001' },
        })
      )
    );
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
    expect(filters?.crmCompanyFilter).toEqual(lit({ id: NIL_UUID }));
  });

  it('keeps a company without domains scoped to its associations', () => {
    const { filters } = recordFilesSoupInput({
      type: 'company',
      id: '00000000-0000-4000-8000-000000000002',
      domains: [],
    });

    expect(filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        lit({
          crmAssociated: { company: '00000000-0000-4000-8000-000000000002' },
        })
      )
    );
  });

  it('lists non-task files associated with a company or attached to emails with its domains', () => {
    const { filters } = recordFilesSoupInput({
      type: 'company',
      id: 'company-1',
      domains: ['acme.com', 'acme.io'],
    });

    expect(filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        or(
          lit({ crmAssociated: { company: 'company-1' } }),
          lit({ emailAttachmentParticipant: { domain: 'acme.com' } }),
          lit({ emailAttachmentParticipant: { domain: 'acme.io' } })
        )
      )
    );
    expect(filters).not.toHaveProperty('crmAssociation');
    expect(filters?.callFilter).toEqual(lit({ callId: NIL_UUID }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
  });

  it('matches a contact through its association or any of its exact addresses', () => {
    const { filters } = recordFilesSoupInput({
      type: 'contact',
      id: 'contact-1',
      emails: ['ada@example.com', 'ada@example.org'],
      companyId: 'company-1',
    });

    expect(filters?.documentFilter).toEqual(
      and(
        NOT_TASK,
        or(
          lit({ crmAssociated: { contact: 'contact-1' } }),
          lit({ emailAttachmentParticipant: { complete: 'ada@example.com' } }),
          lit({ emailAttachmentParticipant: { complete: 'ada@example.org' } })
        )
      )
    );
  });

  it('lists only calls associated with the record', () => {
    const { filters } = recordCallsSoupInput({
      type: 'company',
      id: 'company-1',
      domains: ['acme.com'],
    });

    expect(filters).not.toHaveProperty('callFilter');
    expect(filters).not.toHaveProperty('propertiesFilter');
    expect(filters?.crmAssociation).toEqual({ company: 'company-1' });
    expect(filters?.documentFilter).toEqual(lit({ id: NIL_UUID }));
    expect(filters?.emailFilter).toEqual({
      tree: lit({ threadId: NIL_UUID }),
    });
  });

  it('lists every associated item for references, including other CRM records', () => {
    const input = recordReferencesSoupInput({
      type: 'contact',
      id: 'contact-1',
      emails: ['ada@example.com'],
      companyId: 'company-1',
    });
    expect(input.emailView).toBe('ALL');
    expect(input.filters).toEqual({
      crmAssociation: { contact: 'contact-1' },
      crmContactFilter: lit({ include: true }),
    });
  });

  it('matches nothing and stays off without a record', () => {
    createRoot((dispose) => {
      const [scope, setScope] = createSignal<CrmRecordScope>();
      const createQuery = vi.fn<typeof useSoupItemsQuery>(
        () => ({}) as ReturnType<typeof useSoupItemsQuery>
      );
      useRecordFilesQuery(createQuery, scope);
      const [input, options] = createQuery.mock.calls[0];
      expect(options?.()).toEqual({ enabled: false });
      expect(input()).toEqual(noRecordItemsSoupInput());
      const record = { type: 'company' as const, id: 'c', domains: [] };
      setScope(record);
      expect(options?.()).toEqual({ enabled: true });
      expect(input()).toEqual(recordFilesSoupInput(record));
      dispose();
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
