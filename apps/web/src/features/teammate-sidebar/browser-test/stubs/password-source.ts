// The team's password items, metadata only, from memory.
import type { PasswordItem } from '../../../passwords/core/types';
import { TEAM_ID } from './data';

export * from '../../../passwords/queries/source';

function item(id: string, name: string, url: string): PasswordItem {
  return {
    id,
    teamId: TEAM_ID,
    name,
    kind: 'login',
    url,
    folderId: null,
    favorite: false,
    version: 1,
    hasTotp: false,
    credentialUse: null,
    cardBrand: null,
    shared: true,
    shareCount: 1,
    sharedWithTeam: true,
    canManage: true,
    canEdit: true,
    createdAt: '2026-11-01T00:00:00Z',
    updatedAt: '2026-11-01T00:00:00Z',
    lastUsedAt: null,
  };
}

export function createPasswordSource() {
  return {
    list: async () => [
      item('item-aws', 'AWS console', 'https://console.aws.amazon.com'),
      item('item-github', 'GitHub deploy bot', 'https://github.com'),
    ],
  };
}
