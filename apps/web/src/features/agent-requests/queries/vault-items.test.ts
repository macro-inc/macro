import { expect, it } from 'vitest';
import { pickerPage } from './vault-items';

const item = (id: string, canGrantToAgent: boolean | null) => ({
  __typename: 'PasswordItem' as const,
  id,
  vaultId: 'team-1',
  name: id,
  kind: 'LOGIN' as const,
  url: 'https://github.com',
  folderId: null,
  favorite: false,
  hasTotp: false,
  creatorId: 'macro|owner@example.com',
  updatedAt: '2026-12-04T00:00:00Z',
  canGrantToAgent,
});

it('never reads an item as sharing now when the server could not tell', () => {
  const page = pickerPage({
    __typename: 'PasswordVault',
    id: 'team-1',
    items: {
      items: [
        item('grantable', true),
        item('review', false),
        item('unknown', null),
      ],
      nextCursor: null,
    },
  });
  expect(
    page.items.map(({ id, canGrantToAgent }) => ({ id, canGrantToAgent }))
  ).toEqual([
    { id: 'grantable', canGrantToAgent: true },
    { id: 'review', canGrantToAgent: false },
    { id: 'unknown', canGrantToAgent: false },
  ]);
  expect(page.more).toBe(false);
});
