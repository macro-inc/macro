import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EmailThread } from './core/email-thread';
import { createThreadReadAdapter } from './thread-read-adapter';

const mocks = vi.hoisted(() => ({
  markSeen: vi.fn(),
}));
const [markReadOnOpen, setMarkReadOnOpen] = createRoot(() =>
  createSignal(true)
);

vi.mock('@app/preferences/email-read-on-open', () => ({
  markEmailReadOnOpen: () => markReadOnOpen(),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: vi.fn() },
}));
vi.mock('@queries/soup/cache', () => ({ refetchSoupEntity: vi.fn() }));
vi.mock('@queries/email/thread', () => ({
  useMarkThreadAsSeenMutation: () => ({
    isPending: false,
    mutate: mocks.markSeen,
  }),
  useMarkThreadAsUnreadMutation: () => ({ isPending: false, mutate: vi.fn() }),
}));

function unreadThread(id: string) {
  return { db_id: id, is_read: false } as EmailThread;
}

function createAdapter() {
  return createRoot((dispose) => {
    const [threadId, setThreadId] = createSignal('thread-1');
    const [thread, setThread] = createSignal<EmailThread | undefined>(
      unreadThread('thread-1')
    );
    const adapter = createThreadReadAdapter(threadId, thread);
    const open = (id: string) => {
      setThreadId(id);
      setThread(unreadThread(id));
    };
    const setRead = (isRead: boolean) => {
      setThread({ db_id: threadId(), is_read: isRead } as EmailThread);
    };
    return { adapter, open, setRead, dispose };
  });
}

afterEach(() => {
  setMarkReadOnOpen(true);
  mocks.markSeen.mockReset();
});

describe('createThreadReadAdapter', () => {
  it('keeps an unread thread unread until it is marked read by hand', () => {
    setMarkReadOnOpen(false);
    const { adapter, open, dispose } = createAdapter();
    try {
      expect(adapter.isThreadMarkedUnread()).toBe(true);
      expect(adapter.markThreadRead()).toBe(true);
      expect(mocks.markSeen).toHaveBeenCalledExactlyOnceWith(
        { threadId: 'thread-1', unread: true },
        expect.anything()
      );
      expect(adapter.isThreadMarkedUnread()).toBe(false);

      open('thread-2');
      expect(adapter.isThreadMarkedUnread()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('offers Mark as read again when the thread turns unread after a read', () => {
    setMarkReadOnOpen(false);
    const { adapter, setRead, dispose } = createAdapter();
    try {
      expect(adapter.markThreadRead()).toBe(true);
      setRead(true);
      expect(adapter.isThreadMarkedUnread()).toBe(false);

      // The cache rolls a refused read back, or a new message arrives.
      setRead(false);
      expect(adapter.isThreadMarkedUnread()).toBe(true);
      expect(adapter.markThreadRead()).toBe(true);
      expect(mocks.markSeen).toHaveBeenCalledTimes(2);
    } finally {
      dispose();
    }
  });

  it('leaves the next thread alone when a read fails after leaving', () => {
    setMarkReadOnOpen(false);
    const { adapter, open, setRead, dispose } = createAdapter();
    try {
      expect(adapter.markThreadRead()).toBe(true);
      open('thread-2');
      setRead(true);

      const [, callbacks] = mocks.markSeen.mock.calls[0];
      callbacks.onError();
      expect(adapter.isThreadMarkedUnread()).toBe(false);
    } finally {
      dispose();
    }
  });

  it('keeps the setting a thread opened with until the next thread opens', () => {
    setMarkReadOnOpen(false);
    const { adapter, open, dispose } = createAdapter();
    try {
      setMarkReadOnOpen(true);
      expect(adapter.isThreadMarkedUnread()).toBe(true);

      open('thread-2');
      expect(adapter.isThreadMarkedUnread()).toBe(false);
    } finally {
      dispose();
    }
  });

  it('marks mail that arrives while open read only as opening the thread did', () => {
    setMarkReadOnOpen(false);
    const off = createAdapter();
    try {
      setMarkReadOnOpen(true);
      expect(off.adapter.markArrivalSeen()).toBe(false);
    } finally {
      off.dispose();
    }

    const { adapter, setRead, dispose } = createAdapter();
    try {
      setRead(true);
      setRead(false);
      expect(adapter.markArrivalSeen()).toBe(true);
      expect(mocks.markSeen).toHaveBeenCalledExactlyOnceWith({
        threadId: 'thread-1',
        unread: true,
      });

      expect(adapter.markThreadUnread()).toBe(true);
      expect(adapter.markArrivalSeen()).toBe(false);
      expect(mocks.markSeen).toHaveBeenCalledOnce();
    } finally {
      dispose();
    }
  });

  it('keeps Mark unread after the unread write lands with the setting on', () => {
    const { adapter, setRead, dispose } = createAdapter();
    try {
      setRead(true);
      expect(adapter.isThreadMarkedUnread()).toBe(false);
      expect(adapter.markThreadUnread()).toBe(true);
      setRead(false);
      expect(adapter.isThreadMarkedUnread()).toBe(true);
    } finally {
      dispose();
    }
  });
});
