import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { message } from '../tests/fixtures';
import { createArrivalReads } from './arrival-reads';

const settle = async () => {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
};

function setup() {
  return createRoot((dispose) => {
    const [arrivals, setArrivals] = createSignal([
      message('a', { is_read: false }),
      message('b', { is_read: false }),
    ]);
    const [unseen, setUnseen] = createSignal<string[]>([]);
    const [threadId, setThreadId] = createSignal('thread');
    const releases: (() => void)[] = [];
    const markThreadSeen = vi.fn(() => true);
    const markNotificationsRead = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          releases.push(resolve);
        })
    );
    const reads = createArrivalReads({
      threadId,
      arrivals,
      unseenNotificationIds: unseen,
      markThreadSeen,
      markNotificationsRead,
    });
    const releaseAll = async () => {
      for (const release of releases.splice(0)) release();
      await settle();
    };
    const release = async (index: number) => {
      releases[index]?.();
      await settle();
    };
    return {
      reads,
      setThreadId,
      setArrivals,
      setUnseen,
      markThreadSeen,
      markNotificationsRead,
      releaseAll,
      release,
      dispose,
    };
  });
}

describe('createArrivalReads', () => {
  it('marks the thread once for mail on screen together, and again for later mail', () => {
    const { reads, setArrivals, markThreadSeen, dispose } = setup();
    try {
      reads.seen('a');
      reads.seen('b');
      expect(markThreadSeen).toHaveBeenCalledOnce();

      setArrivals([
        message('a', { is_read: true }),
        message('b', { is_read: true }),
        message('c', { is_read: false }),
      ]);
      reads.seen('c');
      expect(markThreadSeen).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  it('marks notifications that land after their mail, once at a time and at most three times each', async () => {
    const {
      reads,
      setArrivals,
      setUnseen,
      markNotificationsRead,
      releaseAll,
      dispose,
    } = setup();
    try {
      setArrivals([message('a', { is_read: true })]);
      expect(reads.pending()).toBe('');

      setUnseen(['late']);
      expect(reads.pending()).not.toBe('');
      reads.seen('a');
      reads.seen('a');
      expect(markNotificationsRead).toHaveBeenCalledOnce();

      // A stale refetch brings the same notification back.
      for (const times of [2, 3, 3]) {
        await releaseAll();
        reads.seen('a');
        expect(markNotificationsRead).toHaveBeenCalledTimes(times);
      }

      await releaseAll();
      setUnseen(['late', 'later']);
      reads.seen('a');
      expect(markNotificationsRead).toHaveBeenCalledTimes(4);
    } finally {
      dispose();
    }
  });

  it('writes the notifications with the thread mark when none are loaded here', () => {
    const { reads, markThreadSeen, markNotificationsRead, dispose } = setup();
    try {
      reads.seen('a');
      expect(markThreadSeen).toHaveBeenCalledOnce();
      expect(markNotificationsRead).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it('leaves mail it marked, or mail that came in read, unread once the reader marks it so', async () => {
    const { reads, setArrivals, markThreadSeen, releaseAll, dispose } = setup();
    try {
      reads.seen('a');
      await releaseAll();
      setArrivals([
        message('a', { is_read: true }),
        message('b', { is_read: false }),
        message('c', { is_read: true }),
      ]);
      reads.seen('b');
      setArrivals([
        message('a', { is_read: true }),
        message('b', { is_read: false }),
        message('c', { is_read: false }),
      ]);
      reads.seen('b');
      expect(markThreadSeen).toHaveBeenCalledOnce();

      setArrivals([
        message('a', { is_read: true }),
        message('b', { is_read: false }),
        message('c', { is_read: false }),
        message('d', { is_read: false }),
      ]);
      reads.seen('d');
      expect(markThreadSeen).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  it('looks again once a write settles, for notifications that landed during it', async () => {
    const {
      reads,
      setArrivals,
      setUnseen,
      markNotificationsRead,
      releaseAll,
      dispose,
    } = setup();
    try {
      setArrivals([message('a', { is_read: true })]);
      setUnseen(['first']);
      reads.seen('a');
      expect(reads.pending()).toBe('');

      setUnseen(['first', 'second']);
      reads.seen('a');
      expect(markNotificationsRead).toHaveBeenCalledOnce();

      await releaseAll();
      expect(reads.pending()).not.toBe('');
      reads.seen('a');
      expect(markNotificationsRead).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  it('marks the next thread while a write for the last one is still running', async () => {
    const {
      reads,
      setThreadId,
      setArrivals,
      markThreadSeen,
      markNotificationsRead,
      release,
      dispose,
    } = setup();
    try {
      reads.seen('a');
      setThreadId('next');
      setArrivals([message('x', { is_read: false })]);
      reads.seen('x');
      expect(markThreadSeen).toHaveBeenCalledTimes(2);
      expect(markNotificationsRead).toHaveBeenCalledTimes(2);

      await release(0);
      expect(reads.pending()).toBe('');
      await release(1);
      expect(reads.pending()).not.toBe('');
    } finally {
      dispose();
    }
  });

  it('leaves mail landing below a read card to its own card, notifications too', async () => {
    const {
      reads,
      setArrivals,
      setUnseen,
      markThreadSeen,
      markNotificationsRead,
      releaseAll,
      dispose,
    } = setup();
    try {
      reads.seen('a');
      await releaseAll();
      setArrivals([
        message('a', { is_read: true }),
        message('b', { is_read: true }),
        message('c', { is_read: false }),
      ]);
      setUnseen(['for-c']);
      reads.seen('a');
      expect(markThreadSeen).toHaveBeenCalledOnce();
      expect(markNotificationsRead).toHaveBeenCalledOnce();

      reads.seen('c');
      expect(markThreadSeen).toHaveBeenCalledTimes(2);
      expect(markNotificationsRead).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });
});
