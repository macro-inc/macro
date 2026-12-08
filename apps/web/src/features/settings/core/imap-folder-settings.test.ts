import type { AccountMailSettings } from '@service-email/generated/schemas';
import { expect, it } from 'vitest';
import {
  afterConflictReload,
  currentDraft,
  draftFrom,
  folderChange,
  outsideSync,
  saveError,
  senderPreview,
  settingsChange,
  withIncluded,
  withRole,
} from './imap-folder-settings';

const settings: AccountMailSettings = {
  revision: 3,
  imap: {
    host: 'imap.example.net',
    port: 993,
    username: 'owner',
    tls: 'implicit',
  },
  smtp: {
    host: 'smtp.example.net',
    port: 587,
    username: 'sender',
    tls: 'start_tls',
  },
  folders: [
    {
      id: 'inbox',
      name: 'Inbox',
      monitored: true,
      detectedRole: 'inbox',
      effectiveRole: 'inbox',
      roleOverride: null,
      excluded: false,
    },
    {
      id: 'review',
      name: 'Review',
      monitored: false,
      detectedRole: 'other',
      effectiveRole: 'other',
      roleOverride: null,
      excluded: false,
    },
    {
      id: 'drafts',
      name: 'Drafts',
      monitored: false,
      detectedRole: 'drafts',
      effectiveRole: 'drafts',
      roleOverride: null,
      excluded: false,
    },
  ],
};

it('saves a role and sync choice at the revision they were made on', () => {
  const draft = withIncluded(
    withRole(draftFrom(settings), 'review', 'archive'),
    'review',
    false
  );

  expect(folderChange(draft)).toEqual({
    expectedRevision: 3,
    roleOverrides: { review: 'archive' },
    excludedFolderIds: ['review'],
  });
  expect(
    folderChange(
      withRole(withIncluded(draft, 'review', true), 'review', undefined)
    )
  ).toEqual({ expectedRevision: 3, roleOverrides: {}, excludedFolderIds: [] });
});

it('drops choices made on an older revision once the settings reload', () => {
  const edits = withRole(draftFrom(settings), 'review', 'archive');

  expect(currentDraft(settings, edits)).toBe(edits);
  expect(
    folderChange(currentDraft({ ...settings, revision: 4 }, edits))
  ).toEqual({ expectedRevision: 4, roleOverrides: {}, excludedFolderIds: [] });
});

it('reloads on a conflict and names an invalid choice', () => {
  expect(saveError('conflict')).toBe('imap.settingsChanged');
  expect(saveError('connection_changed')).toBe('imap.settingsChanged');
  expect(saveError('invalid')).toBe('imap.invalidFolders');
  expect(saveError(undefined)).toBe('imap.saveFailed');
});

it('never reports server Drafts as left out of the sync', () => {
  expect(settings.folders.filter(outsideSync).map(({ id }) => id)).toEqual([
    'review',
  ]);
});

it('blocks a second save of the stale revision until a reload succeeds', () => {
  expect(afterConflictReload(false, 3)).toEqual({
    error: 'imap.readFailed',
    staleRevision: 3,
  });
  expect(afterConflictReload(true, 3)).toEqual({
    error: 'imap.settingsChanged',
  });
});

it('previews the From header with the trimmed name, or the bare address', () => {
  expect(senderPreview('  Ada Lovelace ', 'ada@example.net')).toBe(
    'Ada Lovelace <ada@example.net>'
  );
  expect(senderPreview('   ', 'ada@example.net')).toBe('ada@example.net');
});

it('saves only the name when only the name changed', () => {
  const named = { ...settings, displayName: 'Ada' };
  expect(settingsChange(named, draftFrom(named), ' Ada Lovelace ')).toEqual({
    displayName: 'Ada Lovelace',
  });
  expect(settingsChange(named, draftFrom(named), '  ')).toEqual({
    displayName: null,
  });
});

it('saves only the folders when the name is untouched or unchanged', () => {
  const named = { ...settings, displayName: 'Ada' };
  const draft = withRole(draftFrom(named), 'review', 'archive');
  const folders = {
    expectedRevision: 3,
    roleOverrides: { review: 'archive' },
    excludedFolderIds: [],
  };
  expect(settingsChange(named, draft, undefined)).toEqual(folders);
  expect(settingsChange(named, draft, ' Ada ')).toEqual(folders);
});

it('saves the folders and the name together when both changed', () => {
  const draft = withIncluded(draftFrom(settings), 'review', false);
  expect(settingsChange(settings, draft, 'Ada')).toEqual({
    expectedRevision: 3,
    roleOverrides: {},
    excludedFolderIds: ['review'],
    displayName: 'Ada',
  });
});
