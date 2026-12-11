import { describe, expect, it } from 'vitest';
import { type TrashRemovalDetail, trashRecordNames } from './mailbox-removal';

const removal: TrashRemovalDetail['removal'] = {
  id: 'removal',
  kind: 'deletion',
  linkId: null,
  mailbox: null,
  mailboxUserId: null,
  removedBy: 'macro|owner@example.com',
  removedAt: '2026-12-11T23:03:27Z',
  purgeAfter: '2027-01-10T23:03:27Z',
  companies: 2,
  contacts: 2,
};

describe('trashRecordNames', () => {
  it('names each listed company and person as the Trash does, skipping ones with nothing to show', () => {
    const names = trashRecordNames({
      removal,
      companies: [
        {
          id: 'acme',
          name: 'Acme',
          domain: 'acme.example',
          contacts: 1,
          hidden: false,
        },
        {
          id: 'bare',
          name: null,
          domain: 'bare.example',
          contacts: 0,
          hidden: false,
        },
      ],
      contacts: [
        { id: 'ada', name: null, email: 'ada@example.com', hidden: false },
        { id: 'nobody', name: null, email: null, hidden: false },
      ],
    });
    expect([...names]).toEqual([
      ['acme', 'Acme'],
      ['bare', 'bare.example'],
      ['ada', 'ada@example.com'],
    ]);
  });
});
