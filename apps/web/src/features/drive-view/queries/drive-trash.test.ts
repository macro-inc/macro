import type { Item } from '@service-storage/generated/schemas/item';
import { describe, expect, it } from 'vitest';
import { toDriveTrashItem } from './drive-trash';

describe('drive-trash query adapter', () => {
  it('maps deleted documents, folders, and chats into DriveTrashItem', () => {
    const doc: Item = {
      type: 'document',
      documentVersionId: 1,
      id: 'd1',
      name: 'Launch Plan.md',
      fileType: 'md',
      subType: { type: 'skill' },
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      projectId: 'f1',
      owner: 'u1',
    };

    const folder: Item = {
      type: 'project',
      id: 'f1',
      name: 'Launch',
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      parentId: 'f0',
      userId: 'u1',
    };

    const chat: Item = {
      type: 'chat',
      isPersistent: true,
      id: 'c1',
      name: 'Design review',
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      projectId: null,
      userId: 'u1',
    };

    expect(toDriveTrashItem(doc)).toEqual({
      id: 'd1',
      itemType: 'document',
      name: 'Launch Plan.md',
      fileType: 'md',
      subType: 'skill',
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      parentFolderId: 'f1',
      ownerId: 'u1',
    });

    expect(toDriveTrashItem(folder)).toEqual({
      id: 'f1',
      itemType: 'project',
      name: 'Launch',
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      parentFolderId: 'f0',
      ownerId: 'u1',
    });

    expect(toDriveTrashItem(chat)).toEqual({
      id: 'c1',
      itemType: 'chat',
      name: 'Design review',
      deletedAt: '2026-05-15T08:00:00Z',
      updatedAt: '2026-05-14T12:00:00Z',
      parentFolderId: null,
      ownerId: 'u1',
    });
  });
});
