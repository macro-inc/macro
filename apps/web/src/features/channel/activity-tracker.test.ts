import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createActivityTracker } from './activity-tracker';

afterEach(() => {
  vi.useRealTimers();
});

const message = (created_at: string) => ({
  created_at,
  sender_id: 'someone-else',
});

describe('createActivityTracker', () => {
  it('counts what is new from the view recorded when a background tab was left', () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-01-01T10:00:00Z'));
    const [lastViewedAt, setLastViewedAt] = createSignal<string | undefined>(
      '2026-01-01T09:00:00Z'
    );
    const { tracker, dispose } = createRoot((dispose) => ({
      tracker: createActivityTracker({
        lastViewedAt,
        userId: () => 'me',
      }),
      dispose,
    }));
    const beforeOpen = message('2026-01-01T09:30:00Z');
    expect(tracker.isNewMessage(beforeOpen)).toBe(true);

    // The entry view lands; the visit keeps its own last view.
    setLastViewedAt('2026-01-01T10:00:00Z');
    expect(tracker.isNewMessage(beforeOpen)).toBe(true);

    // Parked at 10:05 (that view lands), shown again at 10:30.
    setLastViewedAt('2026-01-01T10:05:00Z');
    vi.setSystemTime(new Date('2026-01-01T10:30:00Z'));
    tracker.dismissNewMessages();
    tracker.resume();
    const whileParked = message('2026-01-01T10:20:00Z');
    expect(tracker.isNewMessage(whileParked)).toBe(true);
    expect(tracker.isNewMessage(beforeOpen)).toBe(false);
    dispose();
  });

  it('counts from when the tab was left while that view is still in flight', () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date('2026-01-01T10:00:00Z'));
    const { tracker, dispose } = createRoot((dispose) => ({
      tracker: createActivityTracker({
        lastViewedAt: () => '2026-01-01T09:00:00Z',
        userId: () => 'me',
      }),
      dispose,
    }));
    // Seen live during the first visit.
    const seenLive = message('2026-01-01T10:02:00Z');
    vi.setSystemTime(new Date('2026-01-01T10:05:00Z'));
    tracker.leave();
    vi.setSystemTime(new Date('2026-01-01T10:06:00Z'));
    tracker.resume();
    expect(tracker.isNewMessage(seenLive)).toBe(false);
    expect(tracker.isNewMessage(message('2026-01-01T10:05:30Z'))).toBe(true);
    dispose();
  });
});
