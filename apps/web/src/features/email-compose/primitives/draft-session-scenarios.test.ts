import { $getRoot, type LexicalEditor } from 'lexical';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import {
  DraftPersistRejected,
  type DraftSaveResult,
  type EmailComposeHost,
  type EmailDraftLifecycleState,
  type EmailDraftRestoration,
  type SaveEmailDraft,
} from '../context/compose-capabilities';
import { decodeBase64Utf8 } from '../core/decode-base64';
import { type LocalDraft, LocalDraftRemoved } from '../core/local-draft';
import { createComposeContext } from '../tests/capabilities';
import { mountEmailComposer } from '../tests/composer';
import { mountReplyComposer } from '../tests/reply';
import { serverDraftSeedId } from './draft-session';
import { resetScheduledNoticesForTests } from './email-send-schedule';

/** A save the durable queue accepted under the composer's own handles. */
const queued = (input: SaveEmailDraft): DraftSaveResult => ({
  draftId: input.clientHandles?.draftId ?? input.draft.db_id ?? undefined,
  threadId:
    input.clientHandles?.threadId ?? input.draft.thread_db_id ?? 'thread',
  inboxId: 'inbox',
  persistence: 'queued',
});
const committed = (draftId = 'server-1'): DraftSaveResult => ({
  draftId,
  threadId: 'thread',
  inboxId: 'inbox',
  persistence: 'committed',
});
const savedInputs = (context: ReturnType<typeof createComposeContext>) =>
  vi.mocked(context.drafts.saveDraft).mock.calls.map(([input]) => input);

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  resetScheduledNoticesForTests();
});

describe('draft session: reply composer', () => {
  it('adopts an existing reply on the first save without a replacement notice', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft).mockResolvedValue(
      committed('existing-reply')
    );
    const state = mountReplyComposer(context);
    const lifecycle = vi.mocked(context.draftLifecycle.observe).mock
      .calls[0][0];
    try {
      state.edit('New text for this reply');
      await vi.advanceTimersByTimeAsync(600);

      const [first] = savedInputs(context);
      expect(first.draft.db_id).toBeUndefined();
      expect(first.clientHandles?.draftId).toBeTruthy();
      expect(lifecycle.draftId()).toBe('existing-reply');
      expect(context.drafts.saveDraft).toHaveBeenCalledOnce();
      expect(context.notices.feedback.alert).not.toHaveBeenCalled();
    } finally {
      state.dispose();
    }
  });

  it.each(['working copy', 'initial server read'])(
    'recognizes a replaced reply from its %s before the live session confirms its ID',
    async (source) => {
      const context = createComposeContext();
      const draft = message('saved-reply', { is_draft: true });
      const localDraft: LocalDraft = {
        key: 'client-handle',
        draftId: 'client-handle',
        serverDraftId: draft.db_id,
        serverThreadId: draft.thread_db_id,
        inboxId: draft.link_id,
        accountId: 'owner',
        generation: 'local-generation',
        revision: 1,
        acknowledgedRevision: 1,
        status: 'synced',
        content: { subject: draft.subject ?? '' },
        attachments: [],
        updatedAt: Date.now(),
      };
      const fromWorkingCopy = source === 'working copy';
      context.drafts.readDraft = vi.fn(async (id) =>
        id === draft.db_id
          ? {
              draft,
              persistence: 'queued' as const,
              local: fromWorkingCopy
                ? { ...localDraft, revision: 2, status: 'dirty' as const }
                : undefined,
            }
          : {
              draft: message(id, { is_draft: true }),
              persistence: 'committed' as const,
            }
      );
      context.drafts.watchDrafts = () => () => {};
      vi.mocked(context.drafts.saveDraft).mockResolvedValue(
        committed('replacement')
      );
      const state = mountReplyComposer(context, undefined, {
        draft,
        localDraft: fromWorkingCopy ? localDraft : undefined,
        initialSavedDraftId: fromWorkingCopy ? undefined : draft.db_id,
      });
      const lifecycle = vi.mocked(context.draftLifecycle.observe).mock
        .calls[0][0];
      try {
        state.edit('More text on the reopened reply');
        expect(lifecycle.draftId()).toBeUndefined();
        await vi.advanceTimersByTimeAsync(600);

        expect(lifecycle.draftId()).toBe('replacement');
        expect(context.notices.feedback.alert).toHaveBeenCalledExactlyOnceWith(
          'The draft changed elsewhere. Your newer text was kept as a new draft.'
        );
      } finally {
        state.dispose();
      }
    }
  );

  it.each([
    {
      name: 'a thread-supplied draft missing from the cache',
      queued: false,
      notices: [
        'The draft changed elsewhere. Your newer text was kept as a new draft.',
        'Previously saved attachments could not be copied to the new draft. Please attach those files again.',
      ],
      files: 0,
    },
    {
      name: 'an explicitly queued draft adopting its first server identity',
      queued: true,
      notices: [],
      files: 1,
    },
  ])(
    'reconciles $name without confusing replacement with first save',
    async (scenario) => {
      const context = createComposeContext();
      const draft = message('seed-draft', {
        is_draft: true,
        replying_to_id: 'parent',
        attachments_draft: [
          {
            id: 'saved-file',
            content_type: 'text/plain',
            file_name: 'notes.txt',
            s3_key: 'fixture',
            size: 12,
          },
        ],
      });
      const loaded = scenario.queued
        ? { draft, persistence: 'queued' as const }
        : undefined;
      context.drafts.readDraft = async () => loaded;
      context.drafts.watchDrafts = () => () => {};
      vi.mocked(context.drafts.saveDraft).mockResolvedValue(
        committed('replacement')
      );
      const state = mountReplyComposer(context, undefined, {
        draft,
        initialSavedDraftId: serverDraftSeedId(
          draft.db_id,
          await context.drafts.readDraft(draft.db_id)
        ),
      });
      try {
        expect(state.form.attachments.list()).toHaveLength(1);
        state.edit('Later reply text');
        await vi.advanceTimersByTimeAsync(600);

        expect(state.savedDraftId()).toBe('replacement');
        expect(
          decodeBase64Utf8(state.collectDraft()?.body_html ?? '')
        ).toContain('Later reply text');
        expect
          .soft(
            vi
              .mocked(context.notices.feedback.alert)
              .mock.calls.map(([text]) => text)
          )
          .toEqual(scenario.notices);
        expect.soft(state.form.attachments.list()).toHaveLength(scenario.files);
      } finally {
        state.dispose();
      }
    }
  );

  it('preserves the seeded ID as a handle until a save confirms it when lookup has no record', async () => {
    const context = createComposeContext();
    context.drafts.readDraft = vi.fn(async () => undefined);
    context.drafts.watchDrafts = () => () => {};
    const state = mountReplyComposer(context, undefined, {
      draft: message('existing', { is_draft: true }),
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      await state.sendEmail();
      expect(context.drafts.readDraft).toHaveBeenCalledWith('existing', {
        attachments: false,
      });
      expect(context.drafts.saveDraft).toHaveBeenCalledWith(
        expect.objectContaining({
          clientHandles: expect.objectContaining({ draftId: 'existing' }),
        })
      );
    } finally {
      state.dispose();
    }
  });

  it('keeps REST lifecycle reads blocked while the seeded draft identity is unresolved', async () => {
    const context = createComposeContext();
    const pending =
      Promise.withResolvers<
        Awaited<ReturnType<NonNullable<typeof context.drafts.readDraft>>>
      >();
    context.drafts.readDraft = vi.fn(() => pending.promise);
    context.drafts.watchDrafts = () => () => {};
    const draft = message('local', { is_draft: true });
    const state = mountReplyComposer(context, undefined, { draft });
    const observed = vi.mocked(context.draftLifecycle.observe).mock.calls[0][0];
    try {
      expect(observed.draftId()).toBeUndefined();
      await vi.advanceTimersByTimeAsync(0);
      expect(observed.draftId()).toBeUndefined();
      pending.resolve({ draft, persistence: 'queued' });
      await vi.advanceTimersByTimeAsync(0);
      expect(observed.draftId()).toBeUndefined();
      vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
        queued(input)
      );
      await state.sendEmail();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      vi.mocked(context.drafts.readDraft).mockResolvedValue({
        draft: message('server-1', { is_draft: true }),
        persistence: 'committed',
      });
      vi.mocked(context.drafts.saveDraft).mockResolvedValue(committed());
      await state.sendEmail();
      expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
    } finally {
      state.dispose();
    }
  });

  it('still blocks send when local storage identifies the seeded draft as queued', async () => {
    const context = createComposeContext();
    const draft = message('existing', { is_draft: true });
    context.drafts.readDraft = vi.fn(async () => ({
      draft,
      persistence: 'queued' as const,
    }));
    context.drafts.watchDrafts = () => () => {};
    vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
      queued(input)
    );
    const state = mountReplyComposer(context, undefined, { draft });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(context.drafts.readDraft).toHaveBeenCalledWith('existing', {
        attachments: false,
      });
      await state.sendEmail();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
        'Failed to send email',
        { subtext: 'Draft still syncing, try again' }
      );
    } finally {
      state.dispose();
    }
  });

  it('queues saves offline under one handle, refuses to send, then sends once a save commits', async () => {
    const context = createComposeContext();
    vi.mocked(context.connectivity.looksOffline).mockReturnValue(true);
    vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
      queued(input)
    );
    const state = mountReplyComposer(context);
    try {
      state.edit('Typed offline');
      await vi.advanceTimersByTimeAsync(600);
      state.edit('Typed offline, again');
      await vi.advanceTimersByTimeAsync(600);
      const [first, second] = savedInputs(context);
      // Minted handles travel apart from server ids, and every save of the
      // draft reuses them so replays converge on one server row.
      expect(first.draft.db_id).toBeUndefined();
      expect(first.clientHandles?.draftId).toBeTruthy();
      expect(second.clientHandles).toEqual(first.clientHandles);

      await state.sendEmail();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
        'Failed to send email',
        { subtext: "You're offline" }
      );

      vi.mocked(context.connectivity.looksOffline).mockReturnValue(false);
      vi.mocked(context.drafts.saveDraft).mockImplementation(async () =>
        committed('server-1')
      );
      await state.sendEmail();
      expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          message: expect.objectContaining({ db_id: 'server-1' }),
        })
      );
    } finally {
      state.dispose();
    }
  });

  it('asks for a retry when the pre-send save only queued, and sends once it commits', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft)
      .mockImplementationOnce(async (input) => queued(input))
      .mockImplementationOnce(async () => committed('server-2'));
    const state = mountReplyComposer(context);
    try {
      await state.sendEmail();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
        'Failed to send email',
        { subtext: 'Draft still syncing, try again' }
      );
      await state.sendEmail();
      // The retry reused the same handle; the confirmed server id went out.
      const [first, second] = savedInputs(context);
      expect(second.clientHandles).toEqual(first.clientHandles);
      expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          message: expect.objectContaining({ db_id: 'server-2' }),
        })
      );
    } finally {
      state.dispose();
    }
  });

  it('waits for an in-flight first save and sends with the id it confirmed', async () => {
    const context = createComposeContext();
    const first = Promise.withResolvers<DraftSaveResult>();
    vi.mocked(context.drafts.saveDraft)
      .mockReturnValueOnce(first.promise)
      .mockImplementationOnce(async () => committed('server-3'));
    const state = mountReplyComposer(context);
    try {
      state.edit('Quick reply');
      await vi.advanceTimersByTimeAsync(600);
      const send = state.sendEmail();
      await vi.advanceTimersByTimeAsync(0);
      expect(context.drafts.saveDraft).toHaveBeenCalledOnce();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      first.resolve(committed('server-3'));
      await send;
      expect(context.drafts.saveDraft).toHaveBeenCalledTimes(2);
      expect(savedInputs(context)[1].draft.db_id).toBe('server-3');
      expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          message: expect.objectContaining({ db_id: 'server-3' }),
        })
      );
    } finally {
      state.dispose();
    }
  });

  it('aborts the send and keeps the text as a new draft when the pre-send save learns it was already sent', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft)
      .mockRejectedValueOnce(new DraftPersistRejected('DRAFT_ALREADY_SENT'))
      .mockImplementation(async () => committed('server-4'));
    const state = mountReplyComposer(context);
    try {
      state.edit('Text the sent reply lacks');
      await state.sendEmail();
      await vi.advanceTimersByTimeAsync(0);
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      expect(context.notices.feedback.alert).toHaveBeenCalledWith(
        'This scheduled email was sent. Your composer has been updated.'
      );
      expect(context.notices.feedback.alert).toHaveBeenCalledWith(
        'This email was already sent. Your newer text was kept as a new draft and was not sent.'
      );
      await vi.advanceTimersByTimeAsync(600);
      // The text saves under new handles, never into the sent draft.
      const inputs = savedInputs(context);
      expect(inputs).toHaveLength(2);
      expect(inputs[1].draft.db_id).toBeUndefined();
      expect(decodeBase64Utf8(inputs[1].draft.body_html ?? '')).toContain(
        'Text the sent reply lacks'
      );
      expect(inputs[1].clientHandles?.draftId).not.toEqual(
        inputs[0].clientHandles?.draftId
      );
    } finally {
      state.dispose();
    }
  });

  it('latches autosave after a rejection until the draft is discarded', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft)
      .mockRejectedValueOnce(new DraftPersistRejected('INVALID'))
      .mockImplementation(async () => committed('server-5'));
    const state = mountReplyComposer(context);
    try {
      state.edit('Rejected content');
      await vi.advanceTimersByTimeAsync(600);
      expect(context.drafts.saveDraft).toHaveBeenCalledOnce();
      state.edit('Still rejected content');
      await vi.advanceTimersByTimeAsync(600);
      expect(context.drafts.saveDraft).toHaveBeenCalledOnce();
      await state.deleteDraftAndReset();
      await vi.advanceTimersByTimeAsync(0);
      state.edit('Fresh content');
      await vi.advanceTimersByTimeAsync(600);
      expect(context.drafts.saveDraft).toHaveBeenCalledTimes(2);
    } finally {
      state.dispose();
    }
  });

  it('refuses to attach while offline with a blocking notice', async () => {
    const context = createComposeContext();
    vi.mocked(context.connectivity.looksOffline).mockReturnValue(true);
    const state = mountReplyComposer(context);
    try {
      await state.handleAddAttachments([new File(['bytes'], 'notes.txt')]);
      expect(context.notices.blockingNotice).toHaveBeenCalledOnce();
      expect(state.form.attachments.list()).toEqual([]);
    } finally {
      state.dispose();
    }
  });
});

describe('draft session: a reply another tab edits', () => {
  /**
   * One working copy that boxes in several tabs write. Like the store, it
   * refuses a write that expects an older revision and tells every mounted
   * composer about each write.
   */
  function sharedWorkingCopy(context: ReturnType<typeof createComposeContext>) {
    let local: LocalDraft | undefined;
    const listeners = new Set<() => void>();
    const notify = () => {
      for (const listener of listeners) listener();
    };
    let held: Promise<void> | undefined;
    vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
      queued(input)
    );
    context.drafts.saveLocalDraft = vi.fn(async (input) => {
      await held;
      if ((local?.revision ?? 0) !== input.expectedRevision)
        throw new Error('This draft changed while saving');
      const key =
        local?.key ?? input.clientHandles?.draftId ?? input.draft.db_id!;
      local = {
        key,
        draftId: key,
        threadId: 'thread',
        accountId: 'owner',
        generation: 'local-generation',
        revision: (local?.revision ?? 0) + 1,
        acknowledgedRevision: 0,
        status: 'dirty',
        updatedAt: Date.now(),
        content: input.draft,
        attachments: [],
      };
      notify();
      return local;
    });
    context.drafts.readDraft = vi.fn(
      async () =>
        local && {
          draft: message(local.draftId, { is_draft: true }),
          persistence: 'queued' as const,
          local,
        }
    );
    context.drafts.watchDrafts = (changed) => {
      const listener = () => changed();
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    };
    return {
      /** Another tab saves an edit to the copy. */
      editElsewhere() {
        if (!local) throw new Error('No working copy to edit');
        local = {
          ...local,
          revision: local.revision + 1,
          updatedAt: Date.now(),
        };
        notify();
      },
      /** A box that opens the copy as it is now. */
      open(onNewerCopy: () => void) {
        if (!local) throw new Error('No working copy to open');
        return mountReplyComposer(context, undefined, {
          draft: message(local.draftId, {
            is_draft: true,
            replying_to_id: 'parent',
          }),
          localDraft: local,
          onNewerCopy,
        });
      },
      /** Holds this composer's next local writes until the returned release. */
      holdWrites() {
        let release!: () => void;
        held = new Promise((resolve) => {
          release = resolve;
        });
        return () => {
          held = undefined;
          release();
        };
      },
    };
  }

  it('asks to show a newer copy another tab saved once every edit here is written', async () => {
    const context = createComposeContext();
    const copy = sharedWorkingCopy(context);
    const onNewerCopy = vi.fn();
    const root = mountReplyComposer(context, undefined, { onNewerCopy });
    try {
      root.edit('Typed in this tab');
      await vi.advanceTimersByTimeAsync(600);
      expect(onNewerCopy).not.toHaveBeenCalled();

      copy.editElsewhere();
      await vi.advanceTimersByTimeAsync(0);
      expect(onNewerCopy).toHaveBeenCalledOnce();
    } finally {
      root.dispose();
    }
  });

  it('keeps text this tab has not written when another tab saves', async () => {
    const context = createComposeContext();
    const copy = sharedWorkingCopy(context);
    const onNewerCopy = vi.fn();
    const root = mountReplyComposer(context, undefined, { onNewerCopy });
    try {
      root.edit('Typed in this tab');
      await vi.advanceTimersByTimeAsync(600);
      const release = copy.holdWrites();
      root.edit('Typed in this tab, and more');
      await vi.advanceTimersByTimeAsync(0);

      copy.editElsewhere();
      await vi.advanceTimersByTimeAsync(0);
      expect(onNewerCopy).not.toHaveBeenCalled();

      // The held write is refused: the copy changed under it.
      release();
      await vi.advanceTimersByTimeAsync(600);
      copy.editElsewhere();
      await vi.advanceTimersByTimeAsync(0);
      expect(onNewerCopy).not.toHaveBeenCalled();
    } finally {
      root.dispose();
    }
  });

  it.each([
    [
      'a picked send time',
      (root: ReturnType<typeof mountReplyComposer>) =>
        root.handleSendTimeChange(new Date(Date.now() + 86_400_000)),
    ],
    [
      'a dismissed signature',
      (root: ReturnType<typeof mountReplyComposer>) =>
        root.setIncludeSignature(false),
    ],
  ])('keeps %s when another tab saves', async (_name, hold) => {
    const context = createComposeContext();
    const copy = sharedWorkingCopy(context);
    const onNewerCopy = vi.fn();
    const root = mountReplyComposer(context, undefined, { onNewerCopy });
    try {
      root.edit('Typed in this tab');
      await vi.advanceTimersByTimeAsync(600);
      hold(root);
      await vi.advanceTimersByTimeAsync(600);

      copy.editElsewhere();
      await vi.advanceTimersByTimeAsync(0);
      expect(onNewerCopy).not.toHaveBeenCalled();
    } finally {
      root.dispose();
    }
  });

  it.each([
    ['Rewrite', 'rewrite'],
    ['the send-time menu', 'menu'],
  ] as const)(
    'shows a copy another tab saved while %s was open once it closes',
    async (_name, hold) => {
      const context = createComposeContext();
      const copy = sharedWorkingCopy(context);
      const onNewerCopy = vi.fn();
      const [rewriting, setRewriting] = createSignal(false);
      const root = mountReplyComposer(context, undefined, {
        onNewerCopy,
        suppressAutofocus: rewriting,
      });
      const setOpen = (open: boolean) =>
        hold === 'rewrite' ? setRewriting(open) : root.setTimeMenuOpen(open);
      try {
        root.edit('Typed in this tab');
        await vi.advanceTimersByTimeAsync(600);
        setOpen(true);

        copy.editElsewhere();
        await vi.advanceTimersByTimeAsync(0);
        expect(onNewerCopy).not.toHaveBeenCalled();

        setOpen(false);
        await vi.advanceTimersByTimeAsync(0);
        expect(onNewerCopy).toHaveBeenCalledOnce();
      } finally {
        root.dispose();
      }
    }
  );

  it('remounts the other box without either box writing for it', async () => {
    const context = createComposeContext();
    const copy = sharedWorkingCopy(context);
    const typing = vi.fn();
    const root = mountReplyComposer(context, undefined, {
      onNewerCopy: typing,
    });
    const other = vi.fn();
    let box = undefined as ReturnType<typeof mountReplyComposer> | undefined;
    try {
      root.edit('Typed in this tab');
      await vi.advanceTimersByTimeAsync(600);
      box = copy.open(other);
      await vi.advanceTimersByTimeAsync(600);
      const writes = () =>
        vi.mocked(context.drafts.saveLocalDraft!).mock.calls.length;
      const before = writes();

      root.edit('Typed in this tab, then more');
      await vi.advanceTimersByTimeAsync(0);
      expect(other).toHaveBeenCalledOnce();
      // The parent remounts the box from the newest copy.
      box.dispose();
      box = copy.open(vi.fn());
      await vi.advanceTimersByTimeAsync(2000);

      // This tab's immediate write and its debounced one; nothing else.
      expect(writes()).toBe(before + 2);
      expect(typing).not.toHaveBeenCalled();
    } finally {
      box?.dispose();
      root.dispose();
    }
  });
});

describe('draft session: compose composer', () => {
  it.each(['pre-send', 'autosave'])(
    'sends without a draft ID after a failed first %s save',
    async (firstSave) => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft).mockRejectedValue(
        new Error('Draft save unavailable')
      );
      const root = mountEmailComposer(context);
      try {
        root.edit('Send even when draft saving fails');
        if (firstSave === 'autosave') {
          await vi.advanceTimersByTimeAsync(600);
        }
        root.state.context.onSend();
        await vi.advanceTimersByTimeAsync(0);

        expect(savedInputs(context)[0].clientHandles?.draftId).toBeTruthy();
        expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
          expect.objectContaining({
            message: expect.objectContaining({
              db_id: undefined,
              subject: 'Review',
              body_text: expect.stringContaining(
                'Send even when draft saving fails'
              ),
            }),
          })
        );
        if (firstSave === 'autosave') {
          expect(context.notices.feedback.failure).toHaveBeenCalledWith(
            'Failed to save draft'
          );
        } else {
          expect(context.notices.feedback.failure).not.toHaveBeenCalled();
        }
      } finally {
        root.dispose();
      }
    }
  );

  it('keeps queued drafts blocked after a later save fails until the server confirms an ID', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft)
      .mockImplementationOnce(async (input) => queued(input))
      .mockRejectedValueOnce(new Error('Draft save unavailable'))
      .mockImplementationOnce(async () => committed('server-compose'));
    const root = mountEmailComposer(context);
    try {
      root.edit('Wait for the queued draft');
      for (let attempt = 0; attempt < 2; attempt++) {
        root.state.context.onSend();
        await vi.advanceTimersByTimeAsync(0);
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
          'Failed to send email',
          { subtext: 'Draft still syncing, try again' }
        );
      }
      root.state.context.onSend();
      await vi.advanceTimersByTimeAsync(0);
      expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          message: expect.objectContaining({ db_id: 'server-compose' }),
        })
      );
      const [first, second, third] = savedInputs(context);
      expect(second.clientHandles).toEqual(first.clientHandles);
      expect(third.clientHandles).toEqual(first.clientHandles);
    } finally {
      root.dispose();
    }
  });

  it('reuses a confirmed draft ID when its pre-send save fails', async () => {
    const context = createComposeContext();
    vi.mocked(context.drafts.saveDraft)
      .mockResolvedValueOnce(committed('existing-draft'))
      .mockRejectedValueOnce(new Error('Draft save unavailable'));
    const root = mountEmailComposer(context);
    try {
      root.edit('Already saved');
      await vi.advanceTimersByTimeAsync(600);
      root.state.context.onSend();
      await vi.advanceTimersByTimeAsync(0);
      expect(context.delivery.sendMessage).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          message: expect.objectContaining({ db_id: 'existing-draft' }),
        })
      );
    } finally {
      root.dispose();
    }
  });

  it.each(['INVALID', 'DRAFT_ALREADY_SENT'] as const)(
    'does not send a new draft rejected with %s',
    async (code) => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft).mockRejectedValue(
        new DraftPersistRejected(code)
      );
      const root = mountEmailComposer(context);
      try {
        root.edit('Rejected draft');
        root.state.context.onSend();
        await vi.advanceTimersByTimeAsync(0);
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    }
  );

  it.each(['save', 'upload'])(
    'refuses to send an unuploaded attachment after a failed %s',
    async (failure) => {
      const context = createComposeContext();
      const file = new File(['bytes'], 'notes.txt');
      if (failure === 'save') {
        vi.mocked(context.drafts.saveDraft).mockRejectedValue(
          new Error('Draft save unavailable')
        );
      }
      vi.mocked(context.attachmentStorage.uploadAttachments).mockImplementation(
        async (input) => {
          input.onAttachmentUploadFailed?.(file);
          throw new Error('Upload failed');
        }
      );
      const root = mountEmailComposer(context);
      try {
        root.edit('With an attachment');
        await root.state.context.onAddAttachments([file]);
        await vi.advanceTimersByTimeAsync(600);
        root.state.context.onSend();
        await vi.advanceTimersByTimeAsync(10);
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
          'Failed to send email',
          { subtext: 'Attachment not uploaded' }
        );
      } finally {
        root.dispose();
      }
    }
  );
});

describe.each(['reply', 'compose'] as const)(
  'saved %s draft ordering',
  (surface) => {
    const mount = (
      context: ReturnType<typeof createComposeContext>,
      host?: EmailComposeHost
    ) => {
      if (surface === 'reply') {
        const root = mountReplyComposer(context);
        return {
          ...root,
          send: root.sendEmail,
          sendDisabled: root.sendActionDisabled,
          discard: async () => {
            await root.deleteDraftAndReset();
          },
          /** Leaves nothing to save: no text of its own. */
          empty: () => root.edit(''),
          schedule: root.handleSendTimeChange,
          cancelSchedule: root.cancelSchedule,
          addAttachment: (file: File) => root.handleAddAttachments([file]),
          /** The full-screen reply's Back: keeps what was written, then closes. */
          leave: async () => {
            root.flushPending();
            await root.flushLocal();
          },
        };
      }
      const root = mountEmailComposer(context, host);
      return {
        ...root,
        send: async () => {
          root.state.context.onSend();
          await vi.advanceTimersByTimeAsync(0);
        },
        sendDisabled: root.state.context.primaryActionDisabled,
        discard: async () => {
          await root.state.deleteDraftAndReset();
        },
        /** Leaves nothing to save: no text, subject or recipients. */
        empty: () => {
          root.state.context.setRecipients('to', []);
          root.edit('', '');
        },
        schedule: root.state.context.schedule.onSelect,
        cancelSchedule: root.state.context.schedule.onCancel,
        addAttachment: (file: File) =>
          root.state.context.onAddAttachments([file]),
        /** Back out of compose, keeping the draft. */
        leave: () => root.state.flushLocal(),
      };
    };

    it('commits local schedule intent only after queued handles become server-confirmed', async () => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
        queued(input)
      );
      vi.mocked(context.attachmentStorage.uploadAttachments).mockImplementation(
        async ({ attachments, onAttachmentAdded }) => {
          for (const file of attachments) onAttachmentAdded?.(file, 'uploaded');
        }
      );
      const root = mount(context);
      try {
        root.edit('Schedule once synced');
        await root.addAttachment(new File(['bytes'], 'notes.txt'));
        root.schedule(new Date('2027-01-01T12:00:00Z'));
        await vi.advanceTimersByTimeAsync(600);
        await root.send();
        expect(context.delivery.schedule).not.toHaveBeenCalled();
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
          'Failed to schedule email',
          {
            subtext:
              'Draft is not ready to schedule. Resolve any save or connection errors and try again',
          }
        );
        expect(
          context.attachmentStorage.uploadAttachments
        ).not.toHaveBeenCalled();
        const observer = vi.mocked(context.draftLifecycle.observe).mock
          .calls[0][0];
        expect(observer.draftId()).toBeUndefined();
        const [first, second] = savedInputs(context);
        expect(first.clientHandles?.draftId).toBeTruthy();
        expect(second.clientHandles).toEqual(first.clientHandles);
        expect(first.draft).not.toHaveProperty('send_time');
        expect(second.draft).not.toHaveProperty('send_time');

        vi.mocked(context.drafts.saveDraft).mockResolvedValue(
          committed('scheduled-server')
        );
        await root.send();
        expect(savedInputs(context)[2].clientHandles).toEqual(
          first.clientHandles
        );
        expect(
          context.attachmentStorage.uploadAttachments
        ).toHaveBeenCalledExactlyOnceWith(
          expect.objectContaining({
            draftId: 'scheduled-server',
            inboxId: 'inbox',
          })
        );
        expect(context.delivery.schedule).toHaveBeenCalledExactlyOnceWith(
          {
            draftGeneration: 0,
            draftId: 'scheduled-server',
            threadId: 'thread',
            sendTime: '2027-01-01T12:00:00.000Z',
            includeSignature: undefined,
          },
          'inbox'
        );
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    });

    it('reads operation status only under a server-confirmed draft ID', async () => {
      const context = createComposeContext();
      let operationId: Accessor<string | undefined> = () => undefined;
      context.operations = (messageId) => {
        operationId = messageId;
        return { operation: () => undefined, resolve: async () => {} };
      };
      vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
        queued(input)
      );
      const root = mount(context);
      try {
        root.edit('Queued behind the durable queue');
        await vi.advanceTimersByTimeAsync(600);
        expect(savedInputs(context)[0].clientHandles?.draftId).toBeTruthy();
        expect(operationId()).toBeUndefined();

        vi.mocked(context.drafts.saveDraft).mockResolvedValue(
          committed('server-operation')
        );
        root.edit('Confirmed by the server');
        await vi.advanceTimersByTimeAsync(600);
        expect(operationId()).toBe('server-operation');
      } finally {
        root.dispose();
      }
    });

    it('does not send or schedule over a queued update to an existing server draft', async () => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft)
        .mockResolvedValueOnce(committed('existing'))
        .mockImplementation(async (input) => queued(input));
      const root = mount(context);
      try {
        root.edit('Saved online');
        await vi.advanceTimersByTimeAsync(600);
        root.edit('Updated behind the queue');
        await root.send();
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
          'Failed to send email',
          { subtext: 'Draft still syncing, try again' }
        );
        await root.schedule?.(new Date('2027-01-01T12:00:00Z'));
        await root.send();
        expect(context.delivery.schedule).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).toHaveBeenLastCalledWith(
          'Failed to schedule email',
          {
            subtext:
              'Draft is not ready to schedule. Resolve any save or connection errors and try again',
          }
        );
        vi.mocked(context.drafts.saveDraft).mockResolvedValue(
          committed('existing')
        );
        await root.schedule?.(null);
        await root.send();
        expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
      } finally {
        root.dispose();
      }
    });

    it('resumes saving after a schedule-locked rejection is explicitly cancelled', async () => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft).mockResolvedValue(
        committed('existing')
      );
      const root = mount(context);
      try {
        root.edit('Saved content');
        await vi.advanceTimersByTimeAsync(600);
        root.schedule(new Date('2027-01-01T12:00:00Z'));
        vi.mocked(context.drafts.saveDraft).mockImplementationOnce(async () => {
          context.setDraftLifecycle({
            type: 'scheduled',
            draftId: 'existing',
            threadId: 'thread',
            inboxId: 'inbox',
            sendTime: '2027-01-01T12:00:00Z',
            observedAt: Date.now(),
          });
          throw new DraftPersistRejected('INVALID');
        });
        await root.send();
        await vi.advanceTimersByTimeAsync(0);
        expect(context.delivery.schedule).not.toHaveBeenCalled();
        expect(await root.cancelSchedule()).toBe(true);
        root.edit('Editable after cancellation');
        await vi.advanceTimersByTimeAsync(600);
        expect(context.drafts.saveDraft).toHaveBeenCalledTimes(3);
        expect(savedInputs(context)[2].draft.db_id).toBe('existing');
      } finally {
        root.dispose();
      }
    });

    it('does not send a known server draft after autosave has been rejected', async () => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft)
        .mockResolvedValueOnce(committed('existing'))
        .mockRejectedValue(new DraftPersistRejected('UNAUTHORIZED'));
      const root = mount(context);
      try {
        root.edit('Saved online');
        await vi.advanceTimersByTimeAsync(600);
        root.edit('Access revoked');
        await vi.advanceTimersByTimeAsync(600);
        await root.send();
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    });

    /**
     * Saves ride the offline queue and commit later. `acknowledge` makes the
     * server accept the working copy's newest revision and tells mounted
     * composers, as a queue settlement does. `send` is another tab sending
     * the draft: it captures the newest revision and locks the copy.
     */
    function queuedWorkingCopy(
      context: ReturnType<typeof createComposeContext>
    ) {
      let local: LocalDraft | undefined;
      let sentKey: string | undefined;
      let removed:
        | { key: string; discarding: boolean; refusal: Promise<void> }
        | undefined;
      let notify!: () => void;
      // As the store does, a copy another tab removed refuses edits.
      const refuseRemoved = async (copy: LocalDraft | undefined) => {
        if (!removed || copy?.key !== removed.key) return;
        await removed.refusal;
        throw new LocalDraftRemoved(removed.discarding);
      };
      vi.mocked(context.drafts.saveDraft).mockImplementation(async (input) =>
        queued(input)
      );
      context.drafts.saveLocalDraft = vi.fn(async (input) => {
        const key = input.clientHandles?.draftId ?? input.draft.db_id!;
        // A server id addresses the copy its handle created.
        const previous =
          input.clientHandles && input.clientHandles.draftId !== local?.key
            ? undefined
            : local;
        if (previous && previous.key === sentKey)
          throw new Error('Cancel and restore the queued send before editing');
        await refuseRemoved(previous);
        local = {
          key: previous?.key ?? key,
          draftId: previous?.draftId ?? key,
          threadId: input.clientHandles?.threadId ?? 'thread',
          accountId: 'owner',
          generation: 'local-generation',
          revision: (previous?.revision ?? 0) + 1,
          acknowledgedRevision: previous?.acknowledgedRevision ?? 0,
          status: 'dirty',
          updatedAt: Date.now(),
          content: input.draft,
          attachments: [],
        };
        return local;
      });
      context.drafts.readDraft = vi.fn(async (draftId) =>
        local &&
        local.acknowledgedRevision > 0 &&
        [local.key, 'server-draft'].includes(draftId)
          ? {
              draft: message('server-draft', { is_draft: true }),
              persistence:
                local.acknowledgedRevision >= local.revision
                  ? ('committed' as const)
                  : ('queued' as const),
              local,
            }
          : undefined
      );
      context.drafts.watchDrafts = (changed) => {
        notify = () => changed();
        return () => {};
      };
      return {
        acknowledge() {
          if (local) local = { ...local, acknowledgedRevision: local.revision };
          notify();
        },
        send() {
          sentKey = local?.key;
          return {
            generation: 'local-generation',
            revision: local?.revision ?? 0,
          };
        },
        /**
         * Another tab discards the draft: its queue admitted the delete
         * (`discarding`), or the delete or a send already removed the copy.
         * A write to the copy is refused once `refusal` settles.
         */
        remove(discarding: boolean, refusal = Promise.resolve()) {
          if (local) removed = { key: local.key, discarding, refusal };
        },
      };
    }
    const sentElsewhere = {
      type: 'sent' as const,
      draftId: 'server-draft',
      threadId: 'thread',
      inboxId: 'inbox',
      observedAt: 0,
    };
    const newDraftSaves = (
      context: ReturnType<typeof createComposeContext>
    ) => {
      const [first, ...rest] = savedInputs(context);
      return rest.filter(
        (input) =>
          input.clientHandles &&
          input.clientHandles.draftId !== first.clientHandles?.draftId
      );
    };

    it('does not copy a draft sent elsewhere into a new draft after its queued saves commit', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const root = mount(context);
      try {
        root.edit('Reply that another tab sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        const observer = vi.mocked(context.draftLifecycle.observe).mock
          .calls[0][0];
        expect(observer.draftId()).toBe('server-draft');

        context.setDraftLifecycle(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        expect(newDraftSaves(context)).toEqual([]);
        expect(context.notices.feedback.alert).not.toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
      } finally {
        root.dispose();
      }
    });

    it('keeps text the server never acknowledged as a new draft when the draft is sent elsewhere', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        root.edit('Text typed after that save');
        await vi.advanceTimersByTimeAsync(0);

        context.setDraftLifecycle(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        const [kept] = newDraftSaves(context);
        expect(decodeBase64Utf8(kept.draft.body_html ?? '')).toContain(
          'Text typed after that save'
        );
        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
      } finally {
        root.dispose();
      }
    });

    it('does not copy a draft into a new draft when another tab sent edits this tab had not saved', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const root = mount(context);
      try {
        root.edit('Reply that another tab sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        root.edit('Text in the working copy the send carried');
        await vi.advanceTimersByTimeAsync(0);
        // The send lands before this tab's debounced server save.
        const sentCopy = workingCopy.send();
        await vi.advanceTimersByTimeAsync(600);

        context.setDraftLifecycle({ ...sentElsewhere, sentCopy });
        await vi.advanceTimersByTimeAsync(1000);

        expect(newDraftSaves(context)).toEqual([]);
      } finally {
        root.dispose();
      }
    });

    it('keeps text the working copy refused after another tab sent the draft as a new draft', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const root = mount(context);
      try {
        root.edit('Reply that another tab sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        const sentCopy = workingCopy.send();
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(600);

        context.setDraftLifecycle({ ...sentElsewhere, sentCopy });
        await vi.advanceTimersByTimeAsync(1000);

        const [kept] = newDraftSaves(context);
        expect(decodeBase64Utf8(kept.draft.body_html ?? '')).toContain(
          'Text typed after the send'
        );
      } finally {
        root.dispose();
      }
    });

    /**
     * The lifecycle never reports the delivery itself, as when a read of the
     * queued draft is ignored: only a refused save tells the composer.
     * `sent` is what the composer's read of the refused draft answers.
     */
    function readOnlyOnRefusal(
      context: ReturnType<typeof createComposeContext>,
      sent: () => Promise<EmailDraftLifecycleState>
    ) {
      vi.mocked(context.draftLifecycle.observe).mockImplementation(() => ({
        state: () => undefined,
        refresh: vi.fn(async () => undefined),
        refreshIdentity: vi.fn(sent),
      }));
    }
    const refuseNextSave = (context: ReturnType<typeof createComposeContext>) =>
      vi
        .mocked(context.drafts.saveDraft)
        .mockRejectedValueOnce(new DraftPersistRejected('DRAFT_ALREADY_SENT'));

    it('keeps the text a refused save carried as a new draft when the draft was sent elsewhere', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      readOnlyOnRefusal(context, async () => sentElsewhere);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        refuseNextSave(context);
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This scheduled email was sent. Your composer has been updated.'
        );
        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
        const kept = newDraftSaves(context);
        expect(kept).toHaveLength(1);
        expect(kept[0].draft.db_id).toBeUndefined();
        expect(decodeBase64Utf8(kept[0].draft.body_html ?? '')).toContain(
          'Text typed after the send'
        );
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    });

    /** The composer left the draft as sent: it shows the thread or closes. */
    const expectLeftAsSent = (
      root: ReturnType<typeof mount>,
      host: EmailComposeHost
    ) => {
      if ('sendUnavailableReason' in root)
        expect(root.sendUnavailableReason()).toBe(
          'This email has already been sent.'
        );
      else expect(host.showThread).toHaveBeenCalledWith('thread');
    };

    it('leaves a draft sent elsewhere when its refused save carried nothing the sent message lacks', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      let sent: EmailDraftLifecycleState = sentElsewhere;
      readOnlyOnRefusal(context, async () => sent);
      const host = { showThread: vi.fn() };
      const root = mount(context, host);
      try {
        root.edit('Reply that another tab sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        vi.mocked(context.drafts.saveDraft).mockImplementationOnce(async () => {
          // The other tab sent the working copy this save carries.
          sent = { ...sentElsewhere, sentCopy: workingCopy.send() };
          throw new DraftPersistRejected('DRAFT_ALREADY_SENT');
        });
        root.edit('Text in the working copy the send carried');
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This scheduled email was sent. Your composer has been updated.'
        );
        expect(context.notices.feedback.alert).not.toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
        expect(newDraftSaves(context)).toEqual([]);
        expectLeftAsSent(root, host);
      } finally {
        root.dispose();
      }
    });

    it('neither sends nor settles twice when Send is pressed while the refused draft is read', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        refuseNextSave(context);
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(600);
        expect(root.sendDisabled()).toBe(true);
        await root.send();
        await vi.advanceTimersByTimeAsync(0);
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).not.toHaveBeenCalled();
        read.resolve(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        expect(
          vi
            .mocked(context.notices.feedback.alert)
            .mock.calls.filter(
              ([message]) =>
                message ===
                'This scheduled email was sent. Your composer has been updated.'
            )
        ).toHaveLength(1);
        expect(newDraftSaves(context)).toHaveLength(1);
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    });

    it('keeps text typed while the refused draft is read as a new draft', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      const root = mount(context);
      try {
        root.edit('Reply that another tab sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        let sentCopy: ReturnType<typeof workingCopy.send> | undefined;
        vi.mocked(context.drafts.saveDraft).mockImplementationOnce(async () => {
          // The other tab sent the working copy this save carries.
          sentCopy = workingCopy.send();
          throw new DraftPersistRejected('DRAFT_ALREADY_SENT');
        });
        root.edit('Text in the working copy the send carried');
        await vi.advanceTimersByTimeAsync(600);
        root.edit('Text typed while the draft is read');
        await vi.advanceTimersByTimeAsync(0);
        read.resolve({ ...sentElsewhere, sentCopy });
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
        const kept = newDraftSaves(context);
        expect(kept).toHaveLength(1);
        expect(decodeBase64Utf8(kept[0].draft.body_html ?? '')).toContain(
          'Text typed while the draft is read'
        );
      } finally {
        root.dispose();
      }
    });

    it('keeps the text in the editor when the server refuses its new draft as already sent too', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      readOnlyOnRefusal(context, async () => sentElsewhere);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        vi.mocked(context.drafts.saveDraft).mockRejectedValue(
          new DraftPersistRejected('DRAFT_ALREADY_SENT')
        );
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(5000);

        // One copy is kept; its refusal does not start another.
        expect(context.drafts.saveDraft).toHaveBeenCalledTimes(3);
        expect(
          vi
            .mocked(context.notices.feedback.alert)
            .mock.calls.filter(
              ([message]) =>
                message ===
                'This email was already sent. Your newer text was kept as a new draft and was not sent.'
            )
        ).toHaveLength(1);
        expect(context.notices.reportError).toHaveBeenCalledWith(
          new Error('The server refused a kept draft as already sent')
        );
        expect(root.editor.read(() => $getRoot().getTextContent())).toContain(
          'Text typed after the send'
        );
      } finally {
        root.dispose();
      }
    });

    it('leaves a draft the composer dropped while it read the refusal', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      let restored!: (change: EmailDraftRestoration) => void;
      context.drafts.watchRestorations = (listener) => {
        restored = listener;
        return () => {};
      };
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        refuseNextSave(context);
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(600);
        // A restore reseeds the composer before the read answers.
        restored({
          draftId: 'server-draft',
          originalDraftId: 'server-draft',
          threadId: 'thread',
          inboxId: 'inbox',
        });
        await vi.advanceTimersByTimeAsync(0);
        read.resolve(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.feedback.alert).not.toHaveBeenCalledWith(
          'This scheduled email was sent. Your composer has been updated.'
        );
        expect(newDraftSaves(context)).toEqual([]);
      } finally {
        root.dispose();
      }
    });

    it('leaves a draft sent elsewhere to a discard pressed while the refusal is read', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        refuseNextSave(context);
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(600);
        const deleted = Promise.withResolvers<void>();
        vi.mocked(context.drafts.deleteDraft).mockReturnValueOnce(
          deleted.promise
        );
        const discarded = root.discard();
        await vi.advanceTimersByTimeAsync(0);
        read.resolve(sentElsewhere);
        await vi.advanceTimersByTimeAsync(0);
        deleted.reject(new DraftPersistRejected('DRAFT_ALREADY_SENT'));
        await discarded;
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.drafts.deleteDraft).toHaveBeenCalledOnce();
        expect(context.notices.feedback.alert).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).not.toHaveBeenCalled();
        expect(newDraftSaves(context)).toEqual([]);
      } finally {
        root.dispose();
      }
    });

    it('shows nothing once the composer closes while the refusal is read', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      const host = { showThread: vi.fn() };
      const root = mount(context, host);
      root.edit('Reply that another device sends');
      await vi.advanceTimersByTimeAsync(600);
      workingCopy.acknowledge();
      await vi.advanceTimersByTimeAsync(0);
      refuseNextSave(context);
      root.edit('Text typed after the send');
      await vi.advanceTimersByTimeAsync(600);
      root.dispose();
      read.resolve(sentElsewhere);
      await vi.advanceTimersByTimeAsync(1000);

      expect(context.notices.feedback.alert).not.toHaveBeenCalled();
      expect(host.showThread).not.toHaveBeenCalled();
    });

    it('drops the text when a discard fails to delete a draft sent elsewhere', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const read = Promise.withResolvers<EmailDraftLifecycleState>();
      readOnlyOnRefusal(context, () => read.promise);
      const root = mount(context);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        refuseNextSave(context);
        root.edit('Text typed after the send');
        await vi.advanceTimersByTimeAsync(600);
        const unavailable = new Error('Service unavailable');
        vi.mocked(context.drafts.deleteDraft).mockRejectedValueOnce(
          unavailable
        );
        await root.discard();
        read.resolve(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.reportError).toHaveBeenCalledWith(unavailable);
        expect(context.notices.feedback.alert).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).not.toHaveBeenCalled();
        expect(newDraftSaves(context)).toEqual([]);
        expect(
          root.editor.read(() => $getRoot().getTextContent())
        ).not.toContain('Text typed after the send');
      } finally {
        root.dispose();
      }
    });

    it.runIf(surface === 'compose')(
      'keeps the text of a draft refused as sent when its editor is not in place',
      async () => {
        const context = createComposeContext();
        const workingCopy = queuedWorkingCopy(context);
        const read = Promise.withResolvers<EmailDraftLifecycleState>();
        readOnlyOnRefusal(context, () => read.promise);
        const host = { showThread: vi.fn() };
        const root = mountEmailComposer(context, host);
        try {
          root.edit('Reply that another device sends');
          await vi.advanceTimersByTimeAsync(600);
          workingCopy.acknowledge();
          await vi.advanceTimersByTimeAsync(0);
          refuseNextSave(context);
          root.edit('Text typed after the send');
          await vi.advanceTimersByTimeAsync(600);
          // Without its editor the composer cannot tell whether the draft
          // is empty, so it must not leave the text as sent.
          root.state.context.captureEditor(
            undefined as unknown as LexicalEditor
          );
          read.resolve(sentElsewhere);
          await vi.advanceTimersByTimeAsync(1000);

          expect(context.notices.feedback.alert).toHaveBeenCalledWith(
            'This email was already sent. Your newer text was kept as a new draft and was not sent.'
          );
          expect(host.showThread).not.toHaveBeenCalled();
          // Nothing to read the body from, so no empty draft is saved.
          expect(newDraftSaves(context)).toEqual([]);
        } finally {
          root.dispose();
        }
      }
    );

    it('keeps nothing when the draft refused as sent was emptied', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      readOnlyOnRefusal(context, async () => sentElsewhere);
      const host = { showThread: vi.fn() };
      const root = mount(context, host);
      try {
        root.edit('Reply that another device sends');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        vi.mocked(context.drafts.deleteDraft).mockRejectedValueOnce(
          new DraftPersistRejected('DRAFT_ALREADY_SENT')
        );
        root.empty();
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.drafts.deleteDraft).toHaveBeenCalledOnce();
        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'This scheduled email was sent. Your composer has been updated.'
        );
        expect(context.notices.feedback.alert).not.toHaveBeenCalledWith(
          'This email was already sent. Your newer text was kept as a new draft and was not sent.'
        );
        expect(newDraftSaves(context)).toEqual([]);
        expectLeftAsSent(root, host);
      } finally {
        root.dispose();
      }
    });

    it('counts a restored committed draft as saved when it is sent elsewhere', async () => {
      const context = createComposeContext();
      vi.mocked(context.drafts.saveDraft).mockImplementation(async () =>
        committed('server-draft')
      );
      context.drafts.readDraft = vi.fn(async () => ({
        draft: message('server-draft', { is_draft: true }),
        persistence: 'committed' as const,
      }));
      let restored!: (change: EmailDraftRestoration) => void;
      context.drafts.watchRestorations = (listener) => {
        restored = listener;
        return () => {};
      };
      const root = mount(context);
      try {
        root.edit('Reply that is saved');
        await vi.advanceTimersByTimeAsync(600);
        // Restored before its debounced save, so this edit never saves.
        root.edit('Text the restore replaces');
        await vi.advanceTimersByTimeAsync(0);
        restored({
          draftId: 'server-draft',
          originalDraftId: 'server-draft',
          threadId: 'thread',
          inboxId: 'inbox',
        });
        await vi.advanceTimersByTimeAsync(0);

        context.setDraftLifecycle(sentElsewhere);
        await vi.advanceTimersByTimeAsync(1000);

        expect(newDraftSaves(context)).toEqual([]);
      } finally {
        root.dispose();
      }
    });

    const changedElsewhere =
      'The draft changed elsewhere. Your newer text was kept as a new draft.';
    const serverState = (type: 'editing' | 'missing') => ({
      ...sentElsewhere,
      type,
    });

    it.each([
      {
        name: 'is discarding',
        discarding: true,
        // Its delete has not reached the server yet.
        read: serverState('editing'),
        notice: changedElsewhere,
      },
      {
        name: 'has deleted',
        discarding: false,
        read: serverState('missing'),
        notice: changedElsewhere,
      },
      {
        name: 'has sent',
        discarding: false,
        read: sentElsewhere,
        notice:
          'This email was already sent. Your newer text was kept as a new draft and was not sent.',
      },
    ])(
      'keeps text typed while another tab $name the draft as a new draft, with no save warning',
      async ({ discarding, read, notice }) => {
        const context = createComposeContext();
        const workingCopy = queuedWorkingCopy(context);
        readOnlyOnRefusal(context, async () => read);
        const root = mount(context);
        try {
          root.edit('Reply that another tab removes');
          await vi.advanceTimersByTimeAsync(600);
          workingCopy.acknowledge();
          await vi.advanceTimersByTimeAsync(0);
          workingCopy.remove(discarding);
          root.edit('Text typed meanwhile');
          await vi.advanceTimersByTimeAsync(1000);

          expect(context.notices.feedback.failure).not.toHaveBeenCalled();
          expect(
            context.notices.feedback.alert
          ).toHaveBeenCalledExactlyOnceWith(notice);
          const kept = newDraftSaves(context);
          expect(kept).toHaveLength(1);
          expect(decodeBase64Utf8(kept[0].draft.body_html ?? '')).toContain(
            'Text typed meanwhile'
          );
        } finally {
          root.dispose();
        }
      }
    );

    it('leaves at once when another tab discards the draft while text typed since is saving', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      readOnlyOnRefusal(context, async () => serverState('editing'));
      const root = mount(context);
      try {
        root.edit('Reply that another tab discards');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        const [first] = vi.mocked(context.drafts.saveLocalDraft!).mock.calls[0];
        workingCopy.remove(true);
        root.edit('Text typed meanwhile');

        await root.leave();

        const saved = vi.mocked(context.drafts.saveLocalDraft!).mock.lastCall;
        expect(saved?.[0].clientHandles?.draftId).not.toBe(
          first.clientHandles?.draftId
        );
        expect(decodeBase64Utf8(saved?.[0].draft.body_html ?? '')).toContain(
          'Text typed meanwhile'
        );
        expect(context.notices.reportError).not.toHaveBeenCalled();
        expect(context.notices.feedback.failure).not.toHaveBeenCalled();
      } finally {
        root.dispose();
      }
    });

    it('shows no save warning when its own read settles the draft before a refused write returns', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      const root = mount(context);
      try {
        root.edit('Reply that another tab discards');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        const refusal = Promise.withResolvers<void>();
        workingCopy.remove(true, refusal.promise);
        root.edit('Text typed meanwhile');
        await vi.advanceTimersByTimeAsync(0);

        context.setDraftLifecycle(serverState('missing'));
        await vi.advanceTimersByTimeAsync(0);
        refusal.resolve();
        await vi.advanceTimersByTimeAsync(1000);

        expect(context.notices.feedback.failure).not.toHaveBeenCalled();
        expect(context.notices.feedback.alert).toHaveBeenCalledExactlyOnceWith(
          changedElsewhere
        );
        const kept = newDraftSaves(context);
        expect(kept).toHaveLength(1);
        expect(decodeBase64Utf8(kept[0].draft.body_html ?? '')).toContain(
          'Text typed meanwhile'
        );
      } finally {
        root.dispose();
      }
    });

    it('does not hold leaving on a read of a removed copy that never answers', async () => {
      const context = createComposeContext();
      const workingCopy = queuedWorkingCopy(context);
      readOnlyOnRefusal(context, () => new Promise(() => {}));
      const root = mount(context);
      try {
        root.edit('Reply that another tab removed');
        await vi.advanceTimersByTimeAsync(600);
        workingCopy.acknowledge();
        await vi.advanceTimersByTimeAsync(0);
        workingCopy.remove(false);
        root.edit('Text typed meanwhile');
        const left = (async () => {
          try {
            await root.leave();
          } catch (error) {
            return error;
          }
        })();

        await vi.advanceTimersByTimeAsync(10_000);

        // The refusal stands as before: Leave reports it instead of hanging.
        expect(await left).toBeInstanceOf(LocalDraftRemoved);
      } finally {
        root.dispose();
      }
    });
  }
);
