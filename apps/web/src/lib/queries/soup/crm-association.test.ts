import { beforeEach, describe, expect, it, vi } from 'vitest';

const { refreshActiveGraphqlSoupQueries } = vi.hoisted(() => ({
  refreshActiveGraphqlSoupQueries: vi.fn(async () => {}),
}));
vi.mock('./graphql/active-queries', () => ({
  refreshActiveGraphqlSoupQueries,
}));

import {
  inputHasCrmAssociation,
  messageReferencesCrmRecord,
  refreshCrmAssociatedSoupQueries,
} from './crm-association';

/** A registered list's input. */
const list = (filters: object) => ({ initial: { filters } });

// A CRM record's files: no tasks, and associated with the company or mailed by
// one of its addresses.
const files = list({
  documentFilter: {
    and: {
      left: { not: { literal: { subType: 'TASK' } } },
      right: {
        or: {
          left: { literal: { crmAssociated: { company: 'c' } } },
          right: {
            literal: { emailAttachmentParticipant: 'person@example.com' },
          },
        },
      },
    },
  },
});

describe('CRM-associated Soup lists', () => {
  beforeEach(() => {
    refreshActiveGraphqlSoupQueries.mockClear();
  });

  it('recognizes the scope and document literals', () => {
    expect(
      inputHasCrmAssociation(list({ crmAssociation: { contact: 'c' } }))
    ).toBe(true);
    expect(inputHasCrmAssociation(files)).toBe(true);
    expect(
      inputHasCrmAssociation(
        list({ documentFilter: { literal: { subType: 'TASK' } } })
      )
    ).toBe(false);
    expect(inputHasCrmAssociation(list({}))).toBe(false);
    expect(inputHasCrmAssociation(undefined)).toBe(false);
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
      where: inputHasCrmAssociation,
    });
  });
});
