import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { createComposeContext } from '../tests/capabilities';
import { mountEmailComposer } from '../tests/composer';
import { mountReplyComposer } from '../tests/reply';

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

it.each([false, true])(
  'guards Send during attachment verification (attachment list changed: %s)',
  async (changed) => {
    const context = createComposeContext();
    const draft = message('draft', {
      is_draft: true,
      replying_to_id: 'parent',
    });
    const verified = Promise.withResolvers<typeof draft>();
    context.drafts.reloadDraft = vi.fn(() => verified.promise);
    const reply = mountReplyComposer(context, undefined, { draft });
    try {
      reply.edit('Reply with a forwarded attachment');
      reply.form.attachments.add({
        type: 'forwarded',
        attachmentId: 'menu',
        fileName: 'menu.txt',
        mimeType: 'text/plain',
        fileSize: 1,
        registrationUnverified: true,
      });
      const sending = reply.sendEmail();
      await reply.sendEmail();
      expect(context.drafts.reloadDraft).toHaveBeenCalledOnce();
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      const email = 'edited@example.com';
      reply.form.setRecipients('to', [
        {
          kind: 'custom',
          id: email,
          data: { id: email, email, invalid: false },
        },
      ]);
      verified.resolve({
        ...draft,
        attachments_forwarded: [
          { attachment_id: 'menu', filename: 'menu.txt' },
          ...(changed
            ? [{ attachment_id: 'another', filename: 'notes.txt' }]
            : []),
        ],
      });
      await sending;
      if (changed) {
        expect(context.delivery.sendMessage).not.toHaveBeenCalled();
        expect(context.notices.feedback.alert).toHaveBeenCalledWith(
          'Attachments changed. Review them before sending.'
        );
        expect(
          reply.form.attachments.list().map((file) => file.attachmentId)
        ).toEqual(['menu', 'another']);
        await reply.sendEmail();
      }
      expect(context.delivery.sendMessage).toHaveBeenCalledOnce();
      expect(context.delivery.sendMessage).toHaveBeenCalledWith(
        expect.objectContaining({
          message: expect.objectContaining({ to: [{ email }] }),
          forwardedAttachmentIds: changed ? ['menu', 'another'] : ['menu'],
        })
      );
    } finally {
      reply.dispose();
    }
  }
);

it.each(['standalone', 'reply'] as const)(
  'continues attachment upload when Send interrupts debounce: %s',
  async (kind) => {
    const context = createComposeContext();
    context.delivery.queueActive = () => true;
    context.connectivity.looksOffline = () => true;
    context.drafts.saveLocalDraft = vi.fn(async (input) => ({
      key: input.clientHandles?.draftId ?? input.draft.db_id!,
      draftId: input.clientHandles?.draftId ?? input.draft.db_id!,
      threadId:
        input.clientHandles?.threadId ?? input.draft.thread_db_id ?? undefined,
      accountId: 'owner',
      generation: 'local-generation',
      revision: 1,
      acknowledgedRevision: 0,
      status: 'dirty' as const,
      updatedAt: Date.now(),
      content: input.draft,
      attachments: [],
    }));
    const root =
      kind === 'standalone'
        ? mountEmailComposer(context)
        : mountReplyComposer(context);
    try {
      root.edit('Body with still-uploading image');
      context.connectivity.looksOffline = () => false;
      const file = new File(['audit'], 'audit.txt', { type: 'text/plain' });
      if ('state' in root) await root.state.context.onAddAttachments([file]);
      else await root.handleAddAttachments([file]);
      if ('state' in root) root.state.context.onSend();
      else await root.sendEmail();
      await vi.advanceTimersByTimeAsync(0);
      await vi.advanceTimersByTimeAsync(2000);
      expect(context.attachmentStorage.uploadAttachments).toHaveBeenCalled();
    } finally {
      root.dispose();
    }
  }
);

it.each(['standalone', 'reply'] as const)(
  'refuses adding attachments offline and preserves existing files when sending offline: %s',
  async (kind) => {
    const context = createComposeContext();
    context.delivery.queueActive = () => true;
    let offline = true;
    context.connectivity.looksOffline = () => offline;
    const root =
      kind === 'standalone'
        ? mountEmailComposer(context)
        : mountReplyComposer(context);
    const file = new File(['audit'], 'audit.txt');
    const add = () =>
      'state' in root
        ? root.state.context.onAddAttachments([file])
        : root.handleAddAttachments([file]);
    try {
      await add();
      expect(context.notices.blockingNotice).toHaveBeenCalledOnce();
      offline = false;
      await add();
      root.edit('Offline attachment must be preserved');
      offline = true;
      if ('state' in root) root.state.context.onSend();
      else await root.sendEmail();
      await vi.advanceTimersByTimeAsync(0);
      expect(context.delivery.sendMessage).not.toHaveBeenCalled();
      expect(context.notices.feedback.failure).toHaveBeenCalledWith(
        'Failed to send email',
        { subtext: 'Reconnect to send this email.' }
      );
      expect(context.attachmentStorage.removeAttachment).not.toHaveBeenCalled();
    } finally {
      root.dispose();
    }
  }
);
