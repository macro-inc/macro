import type { EmailEntity, EntityData } from '@entity';
import { describe, expect, it } from 'vitest';
import { entityMatchesHomeTab } from './home-item-filter';

function emailEntity(overrides: { isSignal?: boolean } = {}): EmailEntity {
  return {
    type: 'email',
    id: 'thread-1',
    name: 'Thread',
    ownerId: 'owner',
    isRead: false,
    isDraft: false,
    isImportant: false,
    done: false,
    isSignal: overrides.isSignal,
  };
}

const taskEntity = {
  type: 'document',
  id: 'task-1',
  name: 'Task',
  ownerId: 'owner',
  subType: { type: 'task' },
} as EntityData;

// A noise email (server is_signal = false) restored into the cache by a
// websocket notification must not enter the Signal feed.
const noiseEmail = emailEntity({ isSignal: false });
const signalEmail = emailEntity({ isSignal: true });

describe('signal tab', () => {
  it('rejects noise emails', () => {
    expect(entityMatchesHomeTab(noiseEmail, 'signal')).toBe(false);
  });

  it('accepts signal emails', () => {
    expect(entityMatchesHomeTab(signalEmail, 'signal')).toBe(true);
  });

  it('rejects emails cached before the isSignal field shipped', () => {
    expect(entityMatchesHomeTab(emailEntity(), 'signal')).toBe(false);
  });

  it('accepts other entities', () => {
    expect(entityMatchesHomeTab(taskEntity, 'signal')).toBe(true);
  });
});

describe('noise tab', () => {
  it('accepts noise emails', () => {
    expect(entityMatchesHomeTab(noiseEmail, 'noise')).toBe(true);
  });

  it('rejects signal emails', () => {
    expect(entityMatchesHomeTab(signalEmail, 'noise')).toBe(false);
  });

  it('rejects emails cached before the isSignal field shipped', () => {
    expect(entityMatchesHomeTab(emailEntity(), 'noise')).toBe(false);
  });

  it('rejects other entities', () => {
    expect(entityMatchesHomeTab(taskEntity, 'noise')).toBe(false);
  });
});
