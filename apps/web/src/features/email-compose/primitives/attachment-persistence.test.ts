import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import type {
  EmailAttachmentStorage,
  EmailDraftStorage,
  UploadEmailAttachments,
} from '../context/compose-capabilities';
import { createAttachmentPersistence } from './attachment-persistence';
import { createEmailFormState } from './email-form-state';

const disposers: (() => void)[] = [];
afterEach(() => disposers.splice(0).forEach((dispose) => dispose()));

function setup(
  uploadAttachments: (input: UploadEmailAttachments) => Promise<void>,
  confirmRemoval = false,
  reloadDraft?: EmailDraftStorage['reloadDraft'],
  readRemovedForwardedAttachments?: EmailAttachmentStorage['readRemovedForwardedAttachments']
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const form = createEmailFormState({
      viewerEmail: () => undefined,
      inboxes: () => [],
    });
    const services = {
      uploadAttachments: vi.fn(uploadAttachments),
      addForwardedAttachments: vi.fn<
        EmailAttachmentStorage['addForwardedAttachments']
      >(async () => {}),
      completeAttachment: async () => {},
      removeAttachment: vi.fn(async () => {}),
      removeForwardedAttachment: vi.fn(async () => {}),
      readRemovedForwardedAttachments,
    };
    const [draftId, setDraftId] = createSignal('draft');
    const persistence = createAttachmentPersistence({
      services,
      confirmRemoval,
      attachments: form.attachments,
      draftId,
      threadId: () => 'thread',
      inboxId: () => 'secondary-inbox',
      reloadDraft,
    });
    return { form, services, persistence, setDraftId };
  });
}

describe('draft attachment persistence', () => {
  it('waits for earlier content uploads even after their attachment IDs are assigned', async () => {
    const { promise: uploadFinished, resolve: finish } =
      Promise.withResolvers<void>();
    const file = new File(['content'], 'notes.txt');
    const state = setup(async (input) => {
      input.onAttachmentAdded?.(file, 'attachment');
      await uploadFinished;
    });
    state.form.attachments.add({ type: 'local', file });
    const first = state.persistence.upload('draft');
    let secondDone = false;
    const second = state.persistence.upload('draft').then(() => {
      secondDone = true;
    });
    await Promise.resolve();
    expect(secondDone).toBe(false);
    expect(state.persistence.uploading()).toBe(true);
    expect(state.services.uploadAttachments).toHaveBeenCalledOnce();
    finish();
    await Promise.all([first, second]);
    expect(secondDone).toBe(true);
    expect(state.persistence.uploading()).toBe(false);
    expect(state.services.uploadAttachments.mock.calls[0][0].inboxId).toBe(
      'secondary-inbox'
    );
  });

  it('propagates an upload failure and allows a subsequent retry', async () => {
    const file = new File(['content'], 'notes.txt');
    const state = setup(async (input) => {
      input.onAttachmentUploadFailed?.(file);
      throw new Error('Upload failed');
    });
    state.form.attachments.add({ type: 'local', file });
    await expect(state.persistence.upload('draft')).rejects.toThrow(
      'Upload failed'
    );
    expect(state.persistence.uploading()).toBe(false);
    state.services.uploadAttachments.mockImplementationOnce(async (input) => {
      input.onAttachmentAdded?.(file, 'retry-attachment');
    });
    await state.persistence.upload('draft');
    expect(state.form.attachments.list()[0].attachmentId).toBe(
      'retry-attachment'
    );
  });

  it('keeps a removed forwarded file out of the next save', async () => {
    const state = setup(async () => {}, true);
    const menu = {
      type: 'forwarded' as const,
      attachmentId: 'menu',
      registrationPending: true,
      fileName: 'menu.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    const notes = { ...menu, attachmentId: 'notes', fileName: 'notes.txt' };
    state.form.attachments.add(menu);
    state.form.attachments.add(notes);
    expect(state.persistence.forwardingPending()).toBe(true);

    const registered = new Set<string>();
    const started = Promise.withResolvers<void>();
    const finish = Promise.withResolvers<void>();
    state.services.addForwardedAttachments.mockImplementation(
      async ({ attachments }) => {
        started.resolve();
        await finish.promise;
        for (const { attachmentId } of attachments)
          registered.add(attachmentId);
      }
    );
    state.services.removeForwardedAttachment.mockImplementation(async () => {
      if (!registered.delete(menu.attachmentId)) throw new Error('Not found');
    });

    const first = state.persistence.upload('draft');
    await started.promise;
    const uploading = state.persistence.uploading();
    const removed = state.persistence.remove(menu);
    const next = state.persistence.upload('draft');
    finish.resolve();

    const [, success] = await Promise.all([first, removed, next]);
    expect(uploading).toBe(true);
    expect(success).toBe(true);
    expect(state.form.attachments.list()).toEqual([
      { ...notes, registrationPending: false },
    ]);
    expect([...registered]).toEqual([notes.attachmentId]);
    expect(state.persistence.uploading()).toBe(false);
    expect(state.persistence.forwardingPending()).toBe(false);
  });

  it('reconciles an unverified receipt before delivery without registering it again', async () => {
    const reload = vi.fn<NonNullable<EmailDraftStorage['reloadDraft']>>();
    const state = setup(async () => {}, true, reload);
    const unverified = {
      type: 'forwarded' as const,
      attachmentId: 'menu',
      registrationPending: false,
      registrationUnverified: true,
      fileName: 'menu.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    state.form.attachments.add(unverified);
    const local = { type: 'local' as const, file: new File(['text'], 'local') };
    state.form.attachments.add(local);

    reload.mockResolvedValueOnce(undefined);
    expect(await state.persistence.verifyForwarded()).toBe('unavailable');
    expect(state.form.attachments.list()).toEqual([unverified, local]);

    reload.mockResolvedValueOnce({
      db_id: 'draft',
      thread_db_id: 'thread',
      link_id: 'secondary-inbox',
      draft_generation: 0,
      created_at: '2026-12-06T00:00:00Z',
      updated_at: '2026-12-06T00:00:00Z',
      is_draft: true,
      is_read: true,
      labels: [],
      to: [],
      cc: [],
      bcc: [],
      attachments: [],
      attachments_draft: [],
      attachments_forwarded: [
        {
          attachment_id: 'server-only',
          filename: 'added-elsewhere.txt',
          mime_type: 'text/plain',
          size_bytes: 1,
        },
      ],
    });
    expect(await state.persistence.verifyForwarded()).toBe('changed');
    expect(state.form.attachments.list()).toEqual([
      local,
      expect.objectContaining({ attachmentId: 'server-only' }),
    ]);
    expect(state.services.addForwardedAttachments).not.toHaveBeenCalled();
  });

  it('orders removal from a reopened composer after its earlier registration', async () => {
    const original = setup(async () => {}, true);
    const reopened = setup(async () => {}, true);
    const forwarded = {
      type: 'forwarded' as const,
      attachmentId: 'menu',
      registrationPending: true,
      fileName: 'menu.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    original.form.attachments.add(forwarded);
    reopened.form.attachments.add(forwarded);
    const started = Promise.withResolvers<void>();
    const finish = Promise.withResolvers<void>();
    original.services.addForwardedAttachments.mockImplementation(async () => {
      started.resolve();
      await finish.promise;
    });
    const registering = original.persistence.upload('draft');
    await started.promise;
    const removing = reopened.persistence.remove(forwarded);
    expect(reopened.services.removeForwardedAttachment).not.toHaveBeenCalled();
    finish.resolve();
    await registering;
    expect(await removing).toBe(true);
    expect(reopened.form.attachments.list()).toEqual([]);
  });

  it.each([true, false])(
    'guards another composer and keeps a re-add (DELETE succeeded: %s)',
    async (succeeded) => {
      const removed = new Set<string>();
      const original = setup(async () => {}, true);
      const reopened = setup(
        async () => {},
        true,
        async () =>
          message('draft', {
            is_draft: true,
            attachments_forwarded: succeeded
              ? []
              : [{ attachment_id: 'menu', filename: 'menu.txt' }],
          }),
        async () => removed
      );
      const forwarded = {
        type: 'forwarded' as const,
        attachmentId: 'menu',
        registrationPending: true,
        fileName: 'menu.txt',
        mimeType: 'text/plain',
        fileSize: 1,
      };
      original.form.attachments.add(forwarded);
      reopened.form.attachments.add(forwarded);
      const started = Promise.withResolvers<void>();
      const finish = Promise.withResolvers<void>();
      original.services.removeForwardedAttachment.mockImplementationOnce(
        async () => {
          started.resolve();
          await finish.promise;
          removed.add(forwarded.attachmentId);
          if (!succeeded) throw new Error('Removal result unavailable');
        }
      );

      const removing = original.persistence.remove(forwarded);
      await started.promise;
      const readded = { ...forwarded, registrationIntent: 'new-forward' };
      original.form.attachments.replace([readded]);
      const registering = reopened.persistence.upload('draft');
      finish.resolve();
      if (succeeded) expect(await removing).toBe(true);
      else await expect(removing).rejects.toThrow('Removal result unavailable');
      await registering;

      expect(original.services.removeForwardedAttachment).toHaveBeenCalledWith(
        expect.objectContaining({ allowMissing: true })
      );
      expect(reopened.services.addForwardedAttachments).not.toHaveBeenCalled();
      expect(reopened.persistence.forwardingUnverified()).toBe(true);
      expect(reopened.form.attachments.list()).toHaveLength(1);
      expect(await reopened.persistence.verifyForwarded()).toBe(
        succeeded ? 'changed' : 'ready'
      );
      expect(reopened.form.attachments.list()).toHaveLength(succeeded ? 0 : 1);
      expect(original.form.attachments.list()).toEqual([readded]);

      await original.persistence.upload('draft');
      expect(original.services.addForwardedAttachments).toHaveBeenCalledOnce();
      expect(original.persistence.forwardingPending()).toBe(false);
    }
  );

  it('removes a pending forwarded file when registration failed', async () => {
    const state = setup(async () => {}, true);
    const forwarded = {
      type: 'forwarded' as const,
      attachmentId: 'forwarded',
      registrationPending: true,
      fileName: 'forward.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    state.form.attachments.add(forwarded);
    state.services.addForwardedAttachments.mockRejectedValueOnce(
      new Error('Could not register the file')
    );
    await expect(state.persistence.upload('draft')).rejects.toThrow(
      'Could not register the file'
    );
    expect(state.persistence.forwardingPending()).toBe(true);
    await expect(state.persistence.remove(forwarded)).resolves.toBe(true);
    expect(state.services.removeForwardedAttachment).toHaveBeenCalledWith(
      expect.objectContaining({ allowMissing: true })
    );
    expect(state.form.attachments.list()).toEqual([]);
  });

  it('retries only the unregistered files after partial success', async () => {
    const state = setup(async () => {}, true);
    const first = {
      type: 'forwarded' as const,
      attachmentId: 'first',
      registrationPending: true,
      fileName: 'first.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    state.form.attachments.add(first);
    state.form.attachments.add({ ...first, attachmentId: 'second' });
    state.services.addForwardedAttachments.mockImplementationOnce(
      async ({ onRegistered }) => {
        onRegistered?.(first.attachmentId);
        throw new Error('Second file failed');
      }
    );
    await expect(state.persistence.upload('draft')).rejects.toThrow(
      'Second file failed'
    );
    await state.persistence.upload('draft');
    expect(state.services.addForwardedAttachments).toHaveBeenLastCalledWith(
      expect.objectContaining({ attachments: [{ attachmentId: 'second' }] })
    );
  });

  it('requires a replacement draft to register its forwarded attachments', async () => {
    const state = setup(async () => {}, true);
    state.form.attachments.add({
      type: 'forwarded',
      attachmentId: 'forwarded',
      fileName: 'forward.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    });
    expect(state.persistence.forwardingPending()).toBe(false);
    state.persistence.detach();
    state.setDraftId('replacement');
    expect(state.persistence.forwardingPending()).toBe(true);
    await state.persistence.upload('replacement');
    expect(state.persistence.forwardingPending()).toBe(false);
  });

  it('removes local and forwarded attachments through the appropriate operation', async () => {
    const state = setup(async () => {});
    const local = {
      type: 'local' as const,
      file: new File(['x'], 'notes.txt'),
      attachmentId: 'local',
    };
    const forwarded = {
      type: 'forwarded' as const,
      attachmentId: 'forwarded',
      fileName: 'forward.txt',
      mimeType: 'text/plain',
      fileSize: 1,
    };
    state.form.attachments.add(local);
    state.form.attachments.add(forwarded);
    const removals = [
      state.persistence.remove(local),
      state.persistence.remove(forwarded),
    ];
    expect(state.form.attachments.list()).toEqual([]);
    expect(state.services.removeAttachment).toHaveBeenCalledWith({
      draftGeneration: 0,
      draftId: 'draft',
      attachmentId: 'local',
      inboxId: 'secondary-inbox',
    });
    await Promise.all(removals);
    expect(state.services.removeForwardedAttachment).toHaveBeenCalledWith({
      draftGeneration: 0,
      draftId: 'draft',
      attachmentId: 'forwarded',
      inboxId: 'secondary-inbox',
    });
  });

  it('re-uploads files after detach and ignores late callbacks from the obsolete upload', async () => {
    const pending = Promise.withResolvers<void>();
    const file = new File(['content'], 'notes.txt');
    let oldInput: UploadEmailAttachments | undefined;
    const state = setup(async (input) => {
      input.onAttachmentAdded?.(file, 'replacement-attachment');
    });
    state.services.uploadAttachments.mockImplementationOnce(async (input) => {
      oldInput = input;
      input.onAttachmentAdded?.(file, 'old-attachment');
      await pending.promise;
    });
    state.form.attachments.add({ type: 'local', file });
    const oldUpload = state.persistence.upload('draft');
    state.persistence.detach();
    state.setDraftId('replacement');
    expect(state.form.attachments.list()[0].attachmentId).toBeUndefined();
    const newUpload = state.persistence.upload('replacement');
    oldInput?.onAttachmentAdded?.(file, 'late-old-id');
    oldInput?.onAttachmentUploadFailed?.(file);
    expect(state.form.attachments.list()[0].attachmentId).toBe(
      'replacement-attachment'
    );
    pending.resolve();
    await Promise.all([oldUpload, newUpload]);
    expect(state.services.uploadAttachments).toHaveBeenCalledTimes(2);
    expect(state.form.attachments.list()[0].attachmentId).toBe(
      'replacement-attachment'
    );
  });
});

it('keeps durable server attachments visible until removal succeeds, retaining them after failure', async () => {
  const state = setup(async () => {}, true);
  const attachment = {
    type: 'local' as const,
    file: new File(['keep'], 'keep.txt'),
    attachmentId: 'server-file',
    uploaded: true,
  };
  state.form.attachments.add(attachment);
  const pending = Promise.withResolvers<void>();
  state.services.removeAttachment.mockReturnValueOnce(pending.promise);
  const removal = state.persistence.remove(attachment);
  expect(state.persistence.removing()).toBe(true);
  expect(state.form.attachments.list()).toEqual([attachment]);
  pending.reject(new Error('Offline'));
  await expect(removal).rejects.toThrow('Offline');
  expect(state.form.attachments.list()).toEqual([attachment]);
  expect(state.persistence.removing()).toBe(false);
  await state.persistence.remove(attachment);
  expect(state.form.attachments.list()).toEqual([]);
});
