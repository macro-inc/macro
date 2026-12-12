import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  EmailAttachmentChange,
  EmailAttachmentStorage,
  UploadEmailAttachments,
} from '../context/compose-capabilities';
import { createAttachmentPersistence } from './attachment-persistence';
import { createEmailFormState } from './email-form-state';

const disposers: (() => void)[] = [];
afterEach(() => disposers.splice(0).forEach((dispose) => dispose()));

function setup(
  uploadAttachments: (input: UploadEmailAttachments) => Promise<void>,
  confirmRemoval = false
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    const form = createEmailFormState({
      viewerEmail: () => undefined,
      inboxes: () => [],
    });
    const services = {
      uploadAttachments: vi.fn(uploadAttachments),
      addForwardedAttachments: vi.fn(
        async (
          _input: Parameters<
            EmailAttachmentStorage['addForwardedAttachments']
          >[0]
        ) => {}
      ),
      completeAttachment: async () => {},
      removeAttachment: vi.fn(async () => {}),
      removeForwardedAttachment: vi.fn(
        async (_input: EmailAttachmentChange) => {}
      ),
    };
    const [draftId, setDraftId] = createSignal('draft');
    const persistence = createAttachmentPersistence({
      services,
      confirmRemoval,
      attachments: form.attachments,
      draftId,
      inboxId: () => 'secondary-inbox',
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
    await vi.waitFor(() =>
      expect(state.services.removeForwardedAttachment).toHaveBeenCalledWith({
        draftGeneration: 0,
        draftId: 'draft',
        attachmentId: 'forwarded',
        inboxId: 'secondary-inbox',
      })
    );
  });

  const forwardedFile = (attachmentId: string) => ({
    type: 'forwarded' as const,
    attachmentId,
    fileName: `${attachmentId}.txt`,
    mimeType: 'text/plain',
    fileSize: 1,
  });

  it('removes a forwarded file only after the add already under way', async () => {
    const state = setup(async () => {}, true);
    const order: string[] = [];
    const { promise: added, resolve: finishAdd } =
      Promise.withResolvers<void>();
    state.services.addForwardedAttachments.mockImplementation(async (input) => {
      order.push(`add ${input.attachments[0].attachmentId}`);
      await added;
    });
    state.services.removeForwardedAttachment.mockImplementation(
      async (input) => {
        order.push(`remove ${input.attachmentId}`);
      }
    );
    const menu = forwardedFile('menu');
    state.form.attachments.add(menu);
    const save = state.persistence.upload('draft');
    await vi.waitFor(() => expect(order).toEqual(['add menu']));
    const removal = state.persistence.remove(menu);
    await Promise.resolve();
    expect(order).toEqual(['add menu']);
    finishAdd();
    await Promise.all([save, removal]);
    expect(order).toEqual(['add menu', 'remove menu']);
    expect(state.form.attachments.list()).toEqual([]);
  });

  it('does not add back a forwarded file removed while the save waited its turn', async () => {
    const state = setup(async () => {}, true);
    const order: string[] = [];
    const { promise: removed, resolve: finishRemoval } =
      Promise.withResolvers<void>();
    state.services.addForwardedAttachments.mockImplementation(async (input) => {
      order.push(`add ${input.attachments[0].attachmentId}`);
    });
    state.services.removeForwardedAttachment.mockImplementation(
      async (input) => {
        order.push(`remove ${input.attachmentId}`);
        await removed;
      }
    );
    const photo = forwardedFile('photo');
    const menu = forwardedFile('menu');
    state.form.attachments.add(photo);
    state.form.attachments.add(menu);
    const removal = state.persistence.remove(menu);
    const save = state.persistence.upload('draft');
    await vi.waitFor(() => expect(order).toEqual(['remove menu']));
    finishRemoval();
    await Promise.all([removal, save]);
    expect(order).toEqual(['remove menu', 'add photo']);
    expect(state.form.attachments.list()).toEqual([photo]);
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
