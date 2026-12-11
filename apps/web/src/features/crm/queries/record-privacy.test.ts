import { QueryClient } from '@tanstack/solid-query';
import { describe, expect, it } from 'vitest';
import { crmKeys } from './keys';
import { showPrivacyChange } from './record-privacy';

const COMPANY = '00000000-0000-7000-8000-000000000001';
const OTHER_COMPANY = '00000000-0000-7000-8000-000000000002';
const PERSON = '00000000-0000-7000-8000-000000000003';
const OTHER_PERSON = '00000000-0000-7000-8000-000000000004';

function client() {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity } },
  });
  client.setQueryData(crmKeys.company(COMPANY).queryKey, {
    id: COMPANY,
    private: false,
  });
  client.setQueryData(crmKeys.contact(PERSON).queryKey, {
    id: PERSON,
    companyId: COMPANY,
    private: false,
  });
  client.setQueryData(crmKeys.contact(OTHER_PERSON).queryKey, {
    id: OTHER_PERSON,
    companyId: OTHER_COMPANY,
    private: false,
  });
  return client;
}

const stale = (client: QueryClient, key: readonly unknown[]) =>
  client.getQueryState(key)?.isInvalidated;

describe('showPrivacyChange', () => {
  it('shows a private company at once and reads its people again', async () => {
    const queries = client();
    await showPrivacyChange(
      queries,
      { kind: 'company', id: COMPANY },
      { visibility: 'private', eligibility: 'eligible', authoring: true }
    );
    expect(
      queries.getQueryData(crmKeys.company(COMPANY).queryKey)
    ).toMatchObject({ private: true });
    expect(
      queries.getQueryData(crmKeys.recordPrivacy('company', COMPANY).queryKey)
    ).toMatchObject({ visibility: 'private' });
    expect(stale(queries, crmKeys.contact(PERSON).queryKey)).toBe(true);
    expect(stale(queries, crmKeys.contact(OTHER_PERSON).queryKey)).toBe(false);
  });

  it('shows a person shared with the team again', async () => {
    const queries = client();
    queries.setQueryData(crmKeys.contact(PERSON).queryKey, {
      id: PERSON,
      companyId: COMPANY,
      private: true,
    });
    await showPrivacyChange(
      queries,
      { kind: 'contact', id: PERSON },
      { visibility: 'team', eligibility: 'eligible', authoring: true }
    );
    expect(
      queries.getQueryData(crmKeys.contact(PERSON).queryKey)
    ).toMatchObject({ private: false });
    expect(stale(queries, crmKeys.company(COMPANY).queryKey)).toBe(false);
  });
});
