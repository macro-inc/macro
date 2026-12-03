import type { EmailEntity, EntityData } from '@entity';
import { describe, expect, it } from 'vitest';
import { emailEntityMatchesImportance } from './email-signal';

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

const noiseEmail = emailEntity({ isSignal: false });
const signalEmail = emailEntity({ isSignal: true });

describe('emailEntityMatchesImportance', () => {
  it('gates importance-filtered signal queries', () => {
    expect(emailEntityMatchesImportance(noiseEmail, true)).toBe(false);
    expect(emailEntityMatchesImportance(signalEmail, true)).toBe(true);
  });

  it('gates noise queries in the opposite direction', () => {
    expect(emailEntityMatchesImportance(noiseEmail, false)).toBe(true);
    expect(emailEntityMatchesImportance(signalEmail, false)).toBe(false);
  });

  it('rejects rows cached before the isSignal field shipped from both tabs', () => {
    expect(emailEntityMatchesImportance(emailEntity(), true)).toBe(false);
    expect(emailEntityMatchesImportance(emailEntity(), false)).toBe(false);
  });

  it('passes other entities and queries without an importance filter', () => {
    expect(emailEntityMatchesImportance(taskEntity, true)).toBe(true);
    expect(emailEntityMatchesImportance(taskEntity, false)).toBe(true);
    expect(emailEntityMatchesImportance(noiseEmail, undefined)).toBe(true);
  });
});
