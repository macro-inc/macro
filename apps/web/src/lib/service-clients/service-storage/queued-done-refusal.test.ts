import { expect, it } from 'vitest';
import { isRefusedQueuedDone } from './queued-done-refusal';

it.each([
  ['SetEmailThreadsArchived', { input: { threadIds: ['6'], archived: true } }],
  ['SetEmailThreadArchived', { input: { threadId: '6', archived: true } }],
  [
    'UpdateNotifications',
    { input: { notificationIds: ['n'], operation: 'MARK_DONE' } },
  ],
])('reports a refused queued Done: %s', (operationName, variables) => {
  expect(isRefusedQueuedDone({ operationName, variables })).toBe(true);
});

it.each([
  // Not Done and Undo have their own notices online, and are not this fix.
  ['SetEmailThreadsArchived', { input: { threadIds: ['6'], archived: false } }],
  [
    'UpdateNotifications',
    { input: { notificationIds: ['n'], operation: 'MARK_SEEN' } },
  ],
  // Drafts, calendar and the rest report their own refusals.
  ['SaveEmailDraft', { input: { draftId: 'd' } }],
  ['SetEmailThreadsArchived', {}],
])('leaves other refused writes alone: %s %j', (operationName, variables) => {
  expect(isRefusedQueuedDone({ operationName, variables })).toBe(false);
});
