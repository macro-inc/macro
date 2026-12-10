import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ArchiveThreadOptions } from '../context/email-thread-context';
import type { EmailThread } from '../core/email-thread';
import {
  isTruncatedMiddleMessage,
  isUnreadMessage,
  truncatedMiddleCount,
} from '../core/thread-window';
import { createThreadContext, message, thread } from '../tests/fixtures';
import {
  createEmailThreadState,
  type EmailThreadState,
} from './email-thread-state';
import { threadMessageIsExpanded } from './scroll-to-message';
import { createThreadNavigation } from './thread-navigation';

describe('thread state with an injected source', () => {
  it('adopts a canonical reply identity over a restored local handle despite client clock skew', () =>
    createRoot((dispose) => {
      try {
        const local = message('local-draft', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T12:00:00Z',
        });
        const [snapshot, setSnapshot] = createSignal(
          thread([message('parent'), local])
        );
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot })
        );
        state.drafts.deleteDraftForMessage('parent');
        const restored = {
          ...local,
          body_text: 'Restored reply',
          updated_at: '2026-09-01T13:00:00Z',
        };
        state.drafts.restoreDraftForMessage(restored);
        expect(state.drafts.getDraftForMessage('parent')).toEqual(restored);
        const canonical = {
          ...restored,
          db_id: 'server-draft',
          updated_at: '2026-09-01T10:00:00Z',
        };
        setSnapshot(thread([message('parent'), canonical]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(canonical);
        const edited = {
          ...canonical,
          body_text: 'New canonical edits',
          updated_at: '2026-09-01T11:00:00Z',
        };
        setSnapshot(thread([message('parent'), edited]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(edited);
        state.drafts.deleteDraftForMessage('parent');
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
      } finally {
        dispose();
      }
    }));

  function advancingState(
    markDone: (
      archive: (options?: ArchiveThreadOptions) => boolean,
      threadId?: string
    ) => Promise<boolean>
  ) {
    const archiveThread = vi.fn((_options?: ArchiveThreadOptions) => true);
    const context = createThreadContext({
      thread: () => thread([message('last')]),
    });
    const state = createEmailThreadState(
      {
        ...context,
        createCommands: (snapshot) => ({
          ...context.createCommands(snapshot),
          archiveThread,
        }),
      },
      {
        listNavigation: {
          canNext: () => true,
          canPrevious: () => false,
          next() {},
          previous() {},
          markDone,
        },
      }
    );
    return { state, archiveThread };
  }

  it('archives through the host list so done-and-advance keeps its undo', () =>
    createRoot(async (dispose) => {
      try {
        const markDone = vi.fn(
          async (
            archive: (options?: ArchiveThreadOptions) => boolean,
            _threadId?: string
          ) =>
            // The host picks the next thread and archives without its own
            // navigation, as Email's list navigation does.
            archive({ navigate: false, nextEntityId: 'next' })
        );
        const { state, archiveThread } = advancingState(markDone);
        const onUndoHandle = vi.fn();
        expect(
          state.archiveThreadAndAdvance({
            silent: true,
            onUndoHandle,
            navigate: true,
          })
        ).toBe(true);
        await vi.waitFor(() => expect(archiveThread).toHaveBeenCalledOnce());
        expect(archiveThread).toHaveBeenCalledWith({
          silent: true,
          onUndoHandle,
          navigate: false,
          nextEntityId: 'next',
        });
        // It asks to advance only from the thread it shows.
        expect(markDone.mock.calls[0][1]).toBe(thread([message('last')]).db_id);
      } finally {
        dispose();
      }
    }));

  it('marks the thread done in place when the host has moved on', () =>
    createRoot(async (dispose) => {
      try {
        // The send resolved after the user opened another thread.
        const { state, archiveThread } = advancingState(async () => false);
        state.archiveThreadAndAdvance({ silent: true, navigate: true });
        await vi.waitFor(() => expect(archiveThread).toHaveBeenCalledOnce());
        expect(archiveThread).toHaveBeenCalledWith(
          expect.objectContaining({ silent: true, navigate: false })
        );
      } finally {
        dispose();
      }
    }));

  it('does not mark done a send that was undone first', () =>
    createRoot(async (dispose) => {
      try {
        const { state, archiveThread } = advancingState(async (archive) =>
          archive({ navigate: false })
        );
        state.archiveThreadAndAdvance({
          navigate: true,
          cancelled: () => true,
        });
        await new Promise((resolve) => setTimeout(resolve, 0));
        expect(archiveThread).not.toHaveBeenCalled();
      } finally {
        dispose();
      }
    }));

  it('moves on to the next email from a thread a reply sent here marked done', () =>
    createRoot(async (dispose) => {
      try {
        const [done, setDone] = createSignal(false);
        const archiveThread = vi.fn((_options?: ArchiveThreadOptions) => {
          setDone(true);
          return true;
        });
        const markDone = vi.fn(
          async (archive: (options?: ArchiveThreadOptions) => boolean) =>
            archive({ navigate: false })
        );
        const context = createThreadContext({
          thread: () => thread([message('last')]),
        });
        const state = createEmailThreadState(
          {
            ...context,
            createCommands: (snapshot) => ({
              ...context.createCommands(snapshot),
              archiveThread,
              isThreadDone: done,
            }),
          },
          {
            listNavigation: {
              canNext: () => true,
              canPrevious: () => false,
              next() {},
              previous() {},
              markDone,
            },
          }
        );

        // A thread marked done elsewhere has nothing for Mark done to do.
        setDone(true);
        expect(state.canMarkDone()).toBe(false);
        setDone(false);

        expect(state.archiveThreadAfterSend({ silent: true })).toBe(true);
        expect(state.isThreadDone()).toBe(true);
        expect(state.canMarkDone()).toBe(true);

        expect(state.archiveThreadAndAdvance()).toBe(true);
        await vi.waitFor(() => expect(markDone).toHaveBeenCalledOnce());
        // The host opens the next email; the thread is not archived again.
        await expect(markDone.mock.results[0].value).resolves.toBe(true);
        expect(archiveThread).toHaveBeenCalledOnce();

        // Once the thread is back in the inbox (Undo, Mark as not done), the
        // send's mark is spent: done again from elsewhere, `e` stays off.
        setDone(false);
        expect(state.canMarkDone()).toBe(true);
        setDone(true);
        expect(state.canMarkDone()).toBe(false);
      } finally {
        dispose();
      }
    }));

  it('does not move an open bottom reply to a newly sent message', () =>
    createRoot((dispose) => {
      try {
        const parent = message('parent');
        const [snapshot, setSnapshot] = createSignal(thread([parent]));
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot })
        );
        state.messages.setBottomReplyOpen(true);
        expect(state.messages.bottomReplyOpen()).toBe(true);
        setSnapshot(thread([{ ...parent, body_text: 'Refreshed' }]));
        expect(state.messages.bottomReplyOpen()).toBe(true);
        setSnapshot(thread([parent, message('sent')]));
        expect(state.messages.bottomReplyOpen()).toBe(false);
        // Replying to the new message still requires a deliberate action.
        state.messages.setBottomReplyOpen(true);
        expect(state.messages.bottomReplyOpen()).toBe(true);
        setSnapshot(thread([message('sent')], { db_id: 'another-thread' }));
        expect(state.messages.bottomReplyOpen()).toBe(false);
      } finally {
        dispose();
      }
    }));

  it('keeps a newly restored canonical reply ahead of the unchanged local source handle', () =>
    createRoot((dispose) => {
      try {
        const local = message('local-draft', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T12:00:00Z',
        });
        const [snapshot, setSnapshot] = createSignal(
          thread([message('parent'), local])
        );
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot })
        );
        const restored = {
          ...local,
          db_id: 'server-draft',
          body_text: 'Restored canonical reply',
          updated_at: '2026-09-01T10:00:00Z',
        };
        state.drafts.restoreDraftForMessage(restored);
        expect(state.drafts.getDraftForMessage('parent')).toEqual(restored);
        setSnapshot(thread([message('parent'), { ...local }]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(restored);
        const canonical = {
          ...restored,
          body_text: 'Canonical source caught up',
          updated_at: '2026-09-01T11:00:00Z',
        };
        setSnapshot(thread([message('parent'), canonical]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(canonical);
      } finally {
        dispose();
      }
    }));

  it('explicit restoration reopens a sent reply tombstone without resurrecting stale content', () =>
    createRoot((dispose) => {
      try {
        const sent = message('draft', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T10:00:00Z',
        });
        const [snapshot, setSnapshot] = createSignal(
          thread([message('parent'), sent])
        );
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot })
        );
        state.drafts.deleteDraftForMessage('parent');
        const restored = {
          ...sent,
          body_text: 'Original restored body',
          updated_at: '2026-09-01T11:00:00Z',
        };
        state.drafts.restoreDraftForMessage(restored);
        expect(state.drafts.getDraftForMessage('parent')).toEqual(restored);
        setSnapshot(thread([message('parent'), sent]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(restored);
        const edited = {
          ...restored,
          body_text: 'New edits',
          updated_at: '2026-09-01T12:00:00Z',
        };
        setSnapshot(thread([message('parent'), edited]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(edited);
        state.drafts.deleteDraftForMessage('parent');
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
      } finally {
        dispose();
      }
    }));
  it('retains newer drafts through stale snapshots and does not resurrect discarded replies', () =>
    createRoot((dispose) => {
      try {
        const old = message('draft', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T10:00:00Z',
        });
        const newer = {
          ...old,
          updated_at: '2026-09-01T11:00:00Z',
          body_html_sanitized: '<p>Newer reply</p>',
        };
        const [snapshot, setSnapshot] = createSignal<EmailThread | undefined>(
          thread([message('parent'), old])
        );
        const state = createEmailThreadState(
          createThreadContext({
            thread: snapshot,
          })
        );
        expect(state.drafts.initialDraftsSettled()).toBe(true);
        setSnapshot(thread([message('parent'), newer]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(newer);
        setSnapshot(thread([message('parent'), old]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(newer);
        setSnapshot(thread([message('parent')]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(newer);
        const committed = { ...old, db_id: 'server-id' };
        setSnapshot(thread([message('parent'), committed]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(committed);
        state.drafts.deleteDraftForMessage('parent');
        setSnapshot(thread([message('parent'), newer]));
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
        setSnapshot(thread([message('another')], { db_id: 'another-thread' }));
        expect(state.messages.list().map((message) => message.db_id)).toEqual([
          'another',
        ]);
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
      } finally {
        dispose();
      }
    }));

  it('shows a draft Draft reply wrote after a discard, but never the discarded one', () =>
    createRoot((dispose) => {
      try {
        const discarded = message('discarded', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T10:00:00Z',
        });
        const written = message('written', {
          is_draft: true,
          replying_to_id: 'parent',
          updated_at: '2026-09-01T11:00:00Z',
        });
        const [snapshot, setSnapshot] = createSignal<EmailThread | undefined>(
          thread([message('parent'), discarded])
        );
        const [kept, setKept] = createSignal<readonly string[]>(['discarded']);
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot }),
          {},
          kept
        );
        state.drafts.deleteDraftForMessage('parent');

        setSnapshot(thread([message('parent'), written]));
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
        setKept(['discarded', 'written']);
        expect(state.drafts.getDraftForMessage('parent')).toEqual(written);
        setSnapshot(thread([message('parent'), discarded]));
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
        setSnapshot(thread([message('parent'), written]));
        expect(state.drafts.getDraftForMessage('parent')).toEqual(written);
      } finally {
        dispose();
      }
    }));

  it('stops offering a reply draft once a snapshot shows it was sent', () =>
    createRoot((dispose) => {
      try {
        const draft = message('draft', {
          is_draft: true,
          replying_to_id: 'parent',
          body_html_sanitized: '<p>Reply</p>',
        });
        const [snapshot, setSnapshot] = createSignal(
          thread([message('parent'), draft])
        );
        const state = createEmailThreadState(
          createThreadContext({ thread: snapshot })
        );
        expect(state.drafts.getDraftForMessage('parent')).toEqual(draft);
        setSnapshot(thread([message('parent'), { ...draft, is_draft: false }]));
        expect(state.drafts.getDraftForMessage('parent')).toBeUndefined();
      } finally {
        dispose();
      }
    }));

  it('keeps selection and programmatic scrolling local to each mounted thread', () =>
    createRoot((dispose) => {
      try {
        const source = {
          thread: () => thread([message('one')]),
        };
        const first = createEmailThreadState(createThreadContext(source));
        const second = createEmailThreadState(createThreadContext(source));
        first.messages.setFocused('one');
        first.setIsScrollingToMessage(true);
        expect(first.messages.focusedId()).toBe('one');
        expect(first.isScrollingToMessage()).toBe(true);
        expect(second.messages.focusedId()).toBeUndefined();
        expect(second.isScrollingToMessage()).toBe(false);
      } finally {
        dispose();
      }
    }));
});

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

function openThread(
  initial: EmailThread,
  sends: () => readonly (readonly string[])[] = () => []
) {
  const [snapshot, setSnapshot] = createSignal<EmailThread | undefined>(
    initial
  );
  const threadContext = createThreadContext({ thread: snapshot, sends });
  return createRoot((dispose) => {
    disposers.push(dispose);
    const state = createEmailThreadState(threadContext);
    const navigation = createThreadNavigation(
      { threadId: () => 'thread' },
      state,
      threadContext
    );
    return {
      state,
      setSnapshot,
      cards: () => shownCards(state, navigation.showMiddleMessages()),
      hidden: () =>
        navigation.showMiddleMessages()
          ? 0
          : truncatedMiddleCount(state.messages.openedLength()),
    };
  });
}

/** Each card the message list shows, as `id` (expanded) or `id…` (folded). */
function shownCards(state: EmailThreadState, showMiddle: boolean) {
  const opened = state.messages.openedLength();
  return state.messages.list().flatMap((shown, index) => {
    if (!showMiddle && isTruncatedMiddleMessage(index, opened)) return [];
    const expanded = threadMessageIsExpanded({
      shownExpanded: state.messages.shownExpanded(shown),
      isUnread: isUnreadMessage(shown),
      hasDraft: false,
    });
    return [expanded ? shown.db_id : `${shown.db_id}…`];
  });
}

const READ = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => message(id));

describe('what an open thread keeps as mail arrives', () => {
  it('expands an older card whose optimistic read is rolled back after reopening', () => {
    const open = openThread(thread([message('a'), message('b')]));
    expect(open.cards()).toEqual(['a…', 'b']);

    open.setSnapshot(thread([message('a', { is_read: false }), message('b')]));
    expect(open.cards()).toEqual(['a', 'b']);
  });

  it('keeps the cards the reader sees when new mail arrives', () => {
    const open = openThread(thread(READ));
    expect(open.cards()).toEqual(['a…', 'e…', 'f']);
    expect(open.hidden()).toBe(3);

    const withG = [...READ, message('g', { is_read: false })];
    open.setSnapshot(thread(withG));
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g']);
    expect(open.hidden()).toBe(3);

    // Mail the reader sent from another client, then more mail, keeps every
    // arrival open too.
    const sent = () =>
      message('sent', { internal_date_ts: '2026-09-01T10:00:01Z' });
    open.setSnapshot(thread([...withG, sent()]));
    open.setSnapshot(
      thread([
        ...withG,
        sent(),
        message('h', {
          is_read: false,
          internal_date_ts: '2026-09-01T10:00:02Z',
        }),
      ])
    );
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g', 'sent', 'h']);
  });

  it('keeps an out-of-date cached copy in place and opens the mail it was missing', () => {
    const open = openThread(thread(READ));
    // The network answer brings three messages that opening the thread has
    // already marked read.
    open.setSnapshot(
      thread([...READ, message('g'), message('h'), message('i')])
    );
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g', 'h', 'i']);
    expect(open.hidden()).toBe(3);
  });

  it('keeps new mail out of the hidden run when a message the thread opened with is deleted', () => {
    const open = openThread(thread(READ));
    const arrived = [message('g', { is_read: false }), message('h')];
    open.setSnapshot(thread([...READ, ...arrived]));
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g', 'h']);

    open.setSnapshot(thread([...READ.slice(0, 5), ...arrived]));
    expect(open.cards()).toEqual(['a…', 'd…', 'e…', 'g', 'h']);
    expect(open.hidden()).toBe(2);
  });

  it('keeps mail that arrived while the thread was open in view after every message it opened with is deleted', () => {
    const open = openThread(thread(READ));
    const arrived = ['g', 'h', 'i', 'j'].map((id) => message(id));
    open.setSnapshot(thread([...READ, ...arrived]));
    open.setSnapshot(thread(arrived));
    expect(open.cards()).toEqual(['g', 'h', 'i', 'j']);
    expect(open.hidden()).toBe(0);

    open.setSnapshot(thread([...arrived, message('k'), message('l')]));
    expect(open.cards()).toEqual(['g', 'h', 'i', 'j', 'k', 'l']);
  });

  it('keeps a card open that became the newest when mail arrives after it', () => {
    const open = openThread(thread(READ));
    // The newest message is deleted, so the one above it opens.
    open.setSnapshot(thread(READ.slice(0, 5)));
    expect(open.cards()).toEqual(['a…', 'd…', 'e']);

    open.setSnapshot(thread([...READ.slice(0, 5), message('g')]));
    expect(open.cards()).toEqual(['a…', 'd…', 'e', 'g']);
  });

  it('opens a thread afresh after another thread started loading in its place', () => {
    const open = openThread(thread(READ));
    open.setSnapshot(thread([...READ, message('g')]));
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g']);

    open.setSnapshot(undefined);
    open.setSnapshot(thread([...READ, message('g'), message('h')]));
    expect(open.cards()).toEqual(['a…', 'g…', 'h']);
    expect(open.hidden()).toBe(5);
  });

  it('folds a thread opened afterwards from its own newest message', () => {
    const open = openThread(thread(READ));
    open.setSnapshot(thread([...READ, message('g')]));
    expect(open.cards()).toEqual(['a…', 'e…', 'f', 'g']);

    open.setSnapshot(
      thread(
        ['p', 'q', 'r', 's', 't'].map((id) => message(id)),
        { db_id: 'other' }
      )
    );
    expect(open.cards()).toEqual(['p…', 's…', 't']);
    expect(open.hidden()).toBe(2);
  });

  it('folds the thread again after Mark unread and then Mark read', () => {
    const open = openThread(thread(READ));
    const unread = READ.map((shown) => ({ ...shown, is_read: false }));
    open.setSnapshot(thread(unread, { is_read: false }));
    expect(open.cards()).toEqual(['a', 'b', 'c', 'd', 'e', 'f']);

    open.setSnapshot(thread(READ));
    expect(open.cards()).toEqual(['a…', 'e…', 'f']);
    expect(open.hidden()).toBe(3);
  });

  it('keeps new mail open when opening the thread marks it read', () => {
    // Opening a row marks the thread read before its messages first show.
    const ids = ['g', 'h', 'i'];
    const unread = ids.map((id) => message(id, { is_read: false }));
    const open = openThread(thread([...READ, ...unread]));
    const opened = ['a…', 'b…', 'c…', 'd…', 'e…', 'f…', 'g', 'h', 'i'];
    expect(open.cards()).toEqual(opened);

    open.setSnapshot(thread([...READ, ...ids.map((id) => message(id))]));
    expect(open.cards()).toEqual(opened);
    expect(open.hidden()).toBe(0);
  });
});

describe('what a reply the reader sends folds', () => {
  it('folds the cards above a reply the reader sends, as before', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const open = openThread(
      thread([message('a'), message('b', { is_read: false })]),
      sent
    );
    const read = [message('a'), message('b'), message('g')];
    open.setSnapshot(thread(read));
    expect(open.cards()).toEqual(['a…', 'b', 'g']);

    // Sent from one of the reader's other addresses.
    const reply = message('reply', {
      from: { email: 'alias@example.com' },
      internal_date_ts: '2026-09-01T10:00:01Z',
    });
    setSent([['reply']]);
    open.setSnapshot(thread([...read, reply]));
    expect(open.cards()).toEqual(['a…', 'b…', 'g…', 'reply']);

    open.setSnapshot(
      thread([
        ...read,
        reply,
        message('h', { internal_date_ts: '2026-09-01T10:00:02Z' }),
      ])
    );
    expect(open.cards()).toEqual(['a…', 'b…', 'g…', 'reply', 'h']);
  });

  it('keeps the cards open for mail the reader sent from somewhere else', () => {
    const open = openThread(
      thread([message('a'), message('b', { is_read: false })])
    );
    const read = [message('a'), message('b'), message('g')];
    open.setSnapshot(thread(read));
    const elsewhere = message('mine', {
      from: { email: 'viewer@example.com' },
    });
    open.setSnapshot(thread([...read, elsewhere]));
    expect(open.cards()).toEqual(['a…', 'b', 'g', 'mine']);
  });

  it('keeps unread mail above a reply in view, folded', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const withUnread = READ.map((shown) =>
      shown.db_id === 'c' ? { ...shown, is_read: false } : shown
    );
    const open = openThread(thread(withUnread), sent);
    const opened = ['a…', 'b…', 'c', 'd…', 'e…', 'f'];
    expect(open.cards()).toEqual(opened);

    open.setSnapshot(thread(READ));
    expect(open.cards()).toEqual(opened);

    setSent([['reply']]);
    open.setSnapshot(thread([...READ, message('reply')]));
    expect(open.cards()).toEqual(['a…', 'b…', 'c…', 'd…', 'e…', 'f…', 'reply']);
  });

  it('keeps mail shown after the reply open, even when it sorts above it', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const open = openThread(thread([message('a'), message('b')]), sent);
    setSent([['reply']]);
    const reply = message('reply');
    open.setSnapshot(thread([message('a'), message('b'), reply]));
    expect(open.cards()).toEqual(['a…', 'b…', 'reply']);

    open.setSnapshot(
      thread([message('a'), message('b'), message('late'), reply])
    );
    expect(open.cards()).toEqual(['a…', 'b…', 'late', 'reply']);
  });

  it('keeps mail shown while a reply was sent open when its copy has another id', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const read = [message('a'), message('b')];
    const open = openThread(thread(read), sent);
    setSent([['local']]);
    open.setSnapshot(thread([...read, message('local')]));
    expect(open.cards()).toEqual(['a…', 'b…', 'local']);

    // Mail arrives while the send is being confirmed, then the server's copy,
    // under its own id, takes the place of the one shown.
    open.setSnapshot(thread([...read, message('local'), message('late')]));
    setSent([['local', 'server']]);
    open.setSnapshot(thread([...read, message('late'), message('server')]));
    expect(open.cards()).toEqual(['a…', 'b…', 'late', 'server']);
  });

  it('opens the newest message when a send still being confirmed gives way to its copy', () => {
    const sent = message('sent');
    const open = openThread(thread([...READ, sent, message('pending')]), () => [
      ['pending', 'sent'],
    ]);
    open.setSnapshot(thread([...READ, sent]));
    expect(open.cards().at(-1)).toBe('sent');
  });
});

describe('a reply opened at the bottom of the thread', () => {
  it('stays on the message it was opened on when new mail arrives, until closed', () => {
    const read = [message('a'), message('b')];
    const open = openThread(thread(read));
    open.state.messages.setBottomReplyOpen(true);
    expect(open.state.messages.bottomReplyOpenOn('b')).toBe(true);

    open.setSnapshot(thread([...read, message('c', { is_read: false })]));
    expect(open.state.messages.bottomReplyOpenOn('b')).toBe(true);
    // The new last message has no reply open below it.
    expect(open.state.messages.bottomReplyOpen()).toBe(false);

    open.state.messages.closeBottomReplyOn('b');
    expect(open.state.messages.bottomReplyOpenOn('b')).toBe(false);
  });

  it('keeps the older reply open when the reader also replies to the new mail', () => {
    const read = [message('a'), message('b')];
    const open = openThread(thread(read));
    open.state.messages.setBottomReplyOpen(true);
    open.setSnapshot(thread([...read, message('c', { is_read: false })]));
    open.state.messages.setBottomReplyOpen(true);
    expect(open.state.messages.bottomReplyOpenOn('b')).toBe(true);
    expect(open.state.messages.bottomReplyOpenOn('c')).toBe(true);
  });

  it("stays open on a sent reply, with its draft, when the server's copy takes its place", () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const read = [message('a'), message('b')];
    const open = openThread(thread(read), sent);
    setSent([['local']]);
    open.setSnapshot(thread([...read, message('local')]));
    open.state.messages.setBottomReplyOpen(true);
    open.state.messages.setFocused('local');
    const card = open.state.messages.cardKey(message('local'));

    // The reply's draft can answer the server's id before its copy shows.
    setSent([['local', 'server']]);
    const draft = message('reply-draft', {
      is_draft: true,
      replying_to_id: 'server',
    });
    open.setSnapshot(thread([...read, message('local'), draft]));
    expect(open.state.drafts.getDraftForMessage('local')?.db_id).toBe(
      'reply-draft'
    );

    open.setSnapshot(thread([...read, message('server'), draft]));
    expect(open.state.messages.cardKey(message('server'))).toBe(card);
    expect(open.state.messages.bottomReplyOpen()).toBe(true);
    expect(open.state.messages.focusedId()).toBe('server');
    // The phone's full-screen reply finds its message the same way.
    expect(open.state.messages.shownAs('local')).toBe('server');
    expect(open.state.drafts.getDraftForMessage('server')?.db_id).toBe(
      'reply-draft'
    );

    open.state.drafts.deleteDraftForMessage('local');
    expect(open.state.drafts.getDraftForMessage('server')).toBeUndefined();
  });

  it('gives each copy of one send a card while both show, and the copy shown first keeps its own and its reply', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const read = [message('a'), message('b')];
    const open = openThread(thread(read), sent);
    setSent([['z-local']]);
    open.setSnapshot(thread([...read, message('z-local')]));
    open.state.messages.setBottomReplyOpen(true);
    const card = open.state.messages.cardKey(message('z-local'));

    // Sent in the same second, the server's copy sorts first by id.
    setSent([['z-local', 'a-server']]);
    const draft = message('reply-draft', {
      is_draft: true,
      replying_to_id: 'z-local',
    });
    open.setSnapshot(
      thread([...read, message('z-local'), message('a-server'), draft])
    );
    const keys = open.state.messages
      .list()
      .map((shown) => open.state.messages.cardKey(shown));
    expect(new Set(keys).size).toBe(keys.length);
    expect(open.state.messages.cardKey(message('z-local'))).toBe(card);
    // One reply box, with its draft: on the card it was opened on.
    expect(open.state.messages.bottomReplyOpenOn('z-local')).toBe(true);
    expect(open.state.messages.bottomReplyOpenOn('a-server')).toBe(false);
    expect(open.state.drafts.getDraftForMessage('a-server')).toBeUndefined();

    open.setSnapshot(thread([...read, message('a-server'), draft]));
    expect(open.state.messages.cardKey(message('a-server'))).toBe(card);
    expect(open.state.messages.bottomReplyOpenOn('a-server')).toBe(true);
    expect(open.state.drafts.getDraftForMessage('a-server')?.db_id).toBe(
      'reply-draft'
    );
  });

  it('keeps one card for a reply undone and sent again, and leaves its reply closed', () => {
    const [sent, setSent] = createSignal<readonly (readonly string[])[]>([]);
    const read = [message('a'), message('b')];
    const open = openThread(thread(read), sent);
    setSent([['local', 'resolved']]);
    open.setSnapshot(thread([...read, message('local')]));
    open.state.messages.setBottomReplyOpen(true);
    const card = open.state.messages.cardKey(message('local'));

    // Undo brings the draft back, which no reply on the sent copy answers.
    open.setSnapshot(
      thread([...read, message('resolved', { is_draft: true })])
    );
    expect(open.state.messages.shownAs('local')).toBeUndefined();

    setSent([
      ['local', 'resolved'],
      ['resolved', 'server'],
    ]);
    const draft = message('reply-draft', {
      is_draft: true,
      replying_to_id: 'local',
    });
    open.setSnapshot(thread([...read, message('server'), draft]));
    expect(open.state.messages.cardKey(message('server'))).toBe(card);
    expect(open.state.messages.sameMessage('local', 'server')).toBe(false);
    expect(open.state.messages.bottomReplyOpen()).toBe(false);
    expect(open.state.drafts.getDraftForMessage('server')).toBeUndefined();
  });

  it('forgets its replies when closed while another thread loads, so the thread reopens without them', () => {
    const read = [message('a'), message('b')];
    const open = openThread(thread(read));
    open.state.messages.setBottomReplyOpen(true);

    open.setSnapshot(undefined);
    // The reply area closes it when the thread changes (thread-reply-area.test.ts).
    open.state.messages.setBottomReplyOpen(false);
    open.setSnapshot(thread(read));
    expect(open.state.messages.bottomReplyOpenOn('b')).toBe(false);
  });
});
