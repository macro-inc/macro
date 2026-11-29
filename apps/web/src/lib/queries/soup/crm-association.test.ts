import { beforeEach, describe, expect, it, vi } from 'vitest';

const { refreshActiveGraphqlSoupQueries } = vi.hoisted(() => ({
  refreshActiveGraphqlSoupQueries: vi.fn(async () => {}),
}));
vi.mock('./graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries,
}));

import {
  hasCrmAssociation,
  messageReferencesCrmRecord,
  refreshCrmAssociatedSoupQueries,
} from './crm-association';

const filesBody = {
  df: {
    '&': [
      { '!': { l: { dst: 'task' } } },
      { '|': [{ l: { crm: { company: 'c' } } }, { l: { eap: 'a@b.c' } }] },
    ],
  },
};

describe('CRM-associated Soup lists', () => {
  beforeEach(() => {
    refreshActiveGraphqlSoupQueries.mockClear();
  });

  it('recognizes the scope and document literals', () => {
    expect(hasCrmAssociation({ crma: { contact: 'c' } })).toBe(true);
    expect(hasCrmAssociation(filesBody)).toBe(true);
    expect(hasCrmAssociation({ df: { l: { dst: 'task' } } })).toBe(false);
    expect(hasCrmAssociation({ propf: { l: { crm: {} } } })).toBe(false);
    expect(hasCrmAssociation(undefined)).toBe(false);
  });

  it('recognizes CRM message references', () => {
    expect(
      messageReferencesCrmRecord({
        mentions: [{ entity_type: 'user' }, { entity_type: 'crm_contact' }],
      })
    ).toBe(true);
    expect(
      messageReferencesCrmRecord({
        attachments: [{ entity_type: 'crm_company' }],
      })
    ).toBe(true);
    expect(
      messageReferencesCrmRecord({
        mentions: [{ entity_type: 'document' }],
        attachments: [{ entity_type: 'document' }],
      })
    ).toBe(false);
    expect(messageReferencesCrmRecord({})).toBe(false);
  });

  it('refreshes the GraphQL lists restricted to a CRM association', async () => {
    await refreshCrmAssociatedSoupQueries();
    expect(refreshActiveGraphqlSoupQueries).toHaveBeenCalledExactlyOnceWith({
      where: hasCrmAssociation,
    });
  });
});
