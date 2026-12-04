import { beforeEach, expect, it } from 'vitest';
import {
  COMPOSER_STORAGE_CLEARED,
  clearComposerStorage,
  composerStorageGeneration,
  composerStorageWritable,
  endComposerSession,
  endComposerStorageClear,
} from './clear-composer-storage';

beforeEach(() => {
  localStorage.clear();
  // Each test signs out on its own.
  endComposerStorageClear();
});

it('clears scoped and legacy drafts and attachments while retaining preferences', () => {
  const keys = [
    'input-value-home-agent-conversation-persist-v0:alice',
    'input-value-agents-new-conversation-persist-v0:bob',
    'input-value-channel-1',
    'task-composer-submission:alice:first',
    'task-composer-submission:alice:first:editing',
    'task-composer-draft',
    'task-composer-draft:channel-1',
    'routine-composer-draft',
    'attachment-tracker-agents-new-conversation-persist-v0:alice',
    'channel-reply-target:channel-1',
  ];
  for (const key of keys) localStorage.setItem(key, 'private draft');
  localStorage.setItem('macro-selected-theme', 'dark');
  localStorage.setItem('task-composer-share-with-team', 'false');
  clearComposerStorage();
  for (const key of keys) expect(localStorage.getItem(key)).toBeNull();
  expect(localStorage.getItem('macro-selected-theme')).toBe('dark');
  expect(localStorage.getItem('task-composer-share-with-team')).toBe('false');
});

it('retires mounted autosavers before wiping their saved data', () => {
  const key = 'task-composer-submission:alice:first:editing';
  localStorage.setItem(key, 'draft');
  let active = true;
  let valueAtRetire: string | null | undefined;
  const retire = () => {
    valueAtRetire = localStorage.getItem(key);
    active = false;
  };
  window.addEventListener(COMPOSER_STORAGE_CLEARED, retire, { once: true });
  clearComposerStorage();
  expect(valueAtRetire).toBe('draft');
  if (active) localStorage.setItem(key, 'late cleanup');
  expect(localStorage.getItem(key)).toBeNull();
});

it('refuses drafts read before a sign-in replaced the session, keeping stored ones', () => {
  localStorage.setItem('input-value-channel-1', 'draft');
  const before = composerStorageGeneration();
  endComposerSession();
  expect(composerStorageWritable(before)).toBe(false);
  expect(composerStorageWritable(composerStorageGeneration())).toBe(true);
  expect(localStorage.getItem('input-value-channel-1')).toBe('draft');
});

it('refuses drafts read before a sign-out or during it', () => {
  const before = composerStorageGeneration();
  expect(composerStorageWritable(before)).toBe(true);
  clearComposerStorage();
  const during = composerStorageGeneration();
  expect(composerStorageWritable(before)).toBe(false);
  expect(composerStorageWritable(during)).toBe(false);
  endComposerStorageClear();
  expect(composerStorageWritable(during)).toBe(false);
  expect(composerStorageWritable(composerStorageGeneration())).toBe(true);
});
