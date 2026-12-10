import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { MessageOperation } from '../../email-message/core/message-operation';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { mountEmailComposer } from '../tests/composer';
import { mountReplyComposer } from '../tests/reply';

beforeEach(() => vi.useFakeTimers({ now: new Date('2026-09-01T12:00:00Z') }));
afterEach(() => vi.useRealTimers());

function mountDraft(kind: 'compose' | 'reply', seeded: MessageOperation) {
  const context = createComposeContext();
  context.accounts.inboxes = () => [
    { id: 'inbox', email_address: 'me@outlook.example', settings: {} },
    { id: 'other', email_address: 'me@gmail.example', settings: {} },
  ];
  const [operation] = createSignal(seeded);
  context.operations = () => ({ operation, resolve: vi.fn() });
  context.setDraftLifecycle({
    type: 'editing',
    draftId: 'draft',
    threadId: 'thread',
    inboxId: 'inbox',
    observedAt: Date.now(),
  });
  const draft = message('draft', {
    is_draft: true,
    replying_to_id: kind === 'reply' ? 'parent' : null,
    operation: seeded,
  });
  const compose =
    kind === 'compose'
      ? mountEmailComposer(context, undefined, { draft })
      : undefined;
  const reply =
    kind === 'reply'
      ? mountReplyComposer(context, undefined, { draft })
      : undefined;
  const pick = async (inboxId: string, senderEmail?: string) => {
    const switched = compose
      ? compose.state.context.onSelectInbox?.(inboxId, senderEmail)
      : reply?.persistDraftOnSenderSwitch(inboxId, senderEmail);
    await vi.advanceTimersByTimeAsync(0);
    await switched;
  };
  return {
    context,
    sender: () =>
      compose
        ? compose.state.context.fromAddress?.()
        : reply?.activeInboxEmail(),
    inboxSwitchBlocked: () =>
      compose
        ? compose.state.context.inboxSwitchBlocked?.()
        : reply?.inboxSwitchBlocked(),
    switchInbox: () => pick('other'),
    pick,
    dispose() {
      compose?.dispose();
      reply?.dispose();
    },
  };
}

it.each(['compose', 'reply'] as const)(
  'moves a %s draft the provider rejected to another inbox',
  async (kind) => {
    const draft = mountDraft(kind, {
      state: 'FAILED',
      issue: 'INVALID_CONTENT',
      revision: '3',
    });
    try {
      expect(draft.inboxSwitchBlocked()).toBe(false);
      await draft.switchInbox();
      expect(draft.context.drafts.transferDraft).toHaveBeenCalledWith(
        expect.objectContaining({
          draftId: 'draft',
          sourceInboxId: 'inbox',
          destinationInboxId: 'other',
        })
      );
    } finally {
      draft.dispose();
    }
  }
);

it.each([
  [
    'compose',
    'an unfinished move',
    { state: 'PENDING', issue: 'MOVE_PENDING' },
  ],
  ['reply', 'an unfinished move', { state: 'PENDING', issue: 'MOVE_PENDING' }],
  [
    'compose',
    'a draft conflict',
    { state: 'CONFLICT', issue: 'DRAFT_CONFLICT' },
  ],
  ['reply', 'a draft conflict', { state: 'CONFLICT', issue: 'DRAFT_CONFLICT' }],
] as const)(
  'keeps a %s draft with %s in its inbox',
  async (kind, _label, seeded) => {
    const draft = mountDraft(kind, { ...seeded, revision: '3' });
    try {
      expect(draft.inboxSwitchBlocked()).toBe(true);
      await draft.switchInbox();
      expect(draft.context.drafts.transferDraft).not.toHaveBeenCalled();
    } finally {
      draft.dispose();
    }
  }
);

it.each(['compose', 'reply'] as const)(
  'sends a %s draft from another address of its inbox while its last move finishes',
  async (kind) => {
    const draft = mountDraft(kind, {
      state: 'PENDING',
      issue: 'MOVE_PENDING',
      revision: '3',
    });
    try {
      await draft.pick('inbox', 'sales@example.com');
      expect(draft.sender()).toBe('sales@example.com');
      expect(draft.context.drafts.saveDraft).toHaveBeenLastCalledWith(
        expect.objectContaining({
          inboxId: 'inbox',
          draft: expect.objectContaining({ sender_email: 'sales@example.com' }),
        })
      );
      expect(draft.context.drafts.transferDraft).not.toHaveBeenCalled();
    } finally {
      draft.dispose();
    }
  }
);
