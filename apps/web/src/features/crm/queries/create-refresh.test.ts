import { registerActiveGraphqlSoupQuery } from '@queries/soup/graphql/active-queries';
import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { refreshCrmCompanyEditLists } from './create-refresh';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

const NIL = '00000000-0000-0000-0000-000000000000';
const input = (filters: object) => ({ initial: { filters } });
const contacts = input({
  crmCompanyFilter: { literal: { id: NIL } },
  crmContactFilter: { literal: { hidden: false } },
});
const companies = input({ crmCompanyFilter: { literal: { hidden: false } } });
const documents = input({ crmCompanyFilter: { literal: { id: NIL } } });

function reader(name: string, listInput: unknown, cacheMaintained: boolean) {
  const read: string[] = [];
  onTestFinished(
    registerActiveGraphqlSoupQuery({
      isEnabled: () => true,
      input: () => listInput,
      cacheMaintained: () => cacheMaintained,
      refresh: async () => {
        read.push(name);
      },
    })
  );
  return read;
}

describe('refreshCrmCompanyEditLists', () => {
  it('reads contact lists the cache maintains, which carry the company name', async () => {
    const reads = [
      reader('maintained contacts', contacts, true),
      reader('unmaintained contacts', contacts, false),
      reader('maintained companies', companies, true),
      reader('unmaintained companies', companies, false),
      reader('documents', documents, false),
    ];

    await refreshCrmCompanyEditLists(true);

    expect(reads.flat().sort()).toEqual([
      'maintained contacts',
      'unmaintained companies',
      'unmaintained contacts',
    ]);
  });

  it('leaves the reads to the queue or network exchange that owns them', async () => {
    const reads = reader('maintained contacts', contacts, true);

    await refreshCrmCompanyEditLists(true, {
      cacheRevalidates: true,
      listsReadAgain: false,
    });

    expect(reads).toEqual([]);
  });
});
