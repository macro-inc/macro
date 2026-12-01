import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { ArchiveThreadOptions } from '../context/email-thread-context';
import type { EmailThread } from '../core/email-thread';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { createEmailThreadState } from './email-thread-state';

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
