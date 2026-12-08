import { expect, it } from 'vitest';
import { retryWhen } from './mailbox-setup';

const NOW = new Date('2026-12-03T12:00:00Z');

it('says when a failed setup is tried again, in the largest whole unit', () => {
  expect(retryWhen('2026-12-03T12:00:30Z', NOW, 'en')).toBe('in 30 seconds');
  expect(retryWhen('2026-12-03T12:05:00Z', NOW, 'en')).toBe('in 5 minutes');
  expect(retryWhen('2026-12-03T14:00:00Z', NOW, 'en')).toBe('in 2 hours');
  expect(retryWhen('2026-12-04T12:00:00Z', NOW, 'en')).toBe('tomorrow');
});

it('says now once the retry is due or the time is unreadable', () => {
  expect(retryWhen('2026-12-03T11:59:00Z', NOW, 'en')).toBe('now');
  expect(retryWhen('not a time', NOW, 'en')).toBe('now');
});
