import { describe, expect, it, vi } from 'vitest';
import type { DraftIdentity } from './draft-session';
import type { DraftFormAttachment } from './email-form-state';
import {
  refuseSend,
  sendRefusalAfterSave,
  sendRefusalBeforeSave,
} from './send-readiness';

const server: DraftIdentity = { kind: 'server', draftId: 's-1', queued: false };
const handle: DraftIdentity = { kind: 'handle', draftId: 'h-1', queued: false };

const uploaded = {
  type: 'local',
  attachmentId: 'a-1',
  uploaded: true,
} as unknown as DraftFormAttachment;
const pending = { type: 'local' } as unknown as DraftFormAttachment;

const ready = {
  identity: server,
  autosaveAllowed: true,
  attachments: [uploaded],
  unqueuedHandleMaySend: false,
};

describe('sendRefusalBeforeSave', () => {
  it('allows offline immediate sends on the durable transport', () => {
    expect(
      sendRefusalBeforeSave({ looksOffline: () => true }, true)
    ).toBeUndefined();
    expect(
      sendRefusalAfterSave({
        ...ready,
        queueActive: true,
        identity: { ...handle, queued: true },
      })
    ).toBeUndefined();
    expect(
      sendRefusalAfterSave({
        ...ready,
        queueActive: true,
        identity: { ...handle, queued: true },
        attachments: [pending],
      })
    ).toBe('attachment-not-uploaded');
  });

  it('refuses only while the device looks offline', () => {
    expect(sendRefusalBeforeSave({ looksOffline: () => true })).toBe('offline');
    expect(
      sendRefusalBeforeSave({ looksOffline: () => false })
    ).toBeUndefined();
  });
});

describe('sendRefusalAfterSave', () => {
  it('refuses an interrupted upload after reopening even though it has an ID', () => {
    const attachment: DraftFormAttachment = {
      type: 'local',
      file: new File(['pending'], 'pending.txt'),
      attachmentId: 'allocated-id',
      uploaded: false,
      uploadPending: true,
    };
    expect(
      sendRefusalAfterSave({
        ...ready,
        queueActive: true,
        attachments: [attachment],
      })
    ).toBe('attachment-not-uploaded');
  });
  it('allows a confirmed server draft with uploaded attachments', () => {
    expect(sendRefusalAfterSave(ready)).toBeUndefined();
  });

  it('refuses a legacy send while autosave is latched, whatever the identity', () => {
    expect(sendRefusalAfterSave({ ...ready, autosaveAllowed: false })).toBe(
      'draft-not-confirmed'
    );
    expect(
      sendRefusalAfterSave({
        ...ready,
        identity: handle,
        autosaveAllowed: false,
        unqueuedHandleMaySend: true,
      })
    ).toBe('draft-not-confirmed');
  });

  it('allows an outbox send after a draft sync failed', () => {
    expect(
      sendRefusalAfterSave({
        ...ready,
        queueActive: true,
        autosaveAllowed: false,
        identity: { ...handle, queued: true },
        attachments: [],
      })
    ).toBeUndefined();
    expect(
      sendRefusalAfterSave({
        ...ready,
        queueActive: true,
        autosaveAllowed: false,
        attachments: [pending],
      })
    ).toBe('attachment-not-uploaded');
  });

  it('refuses a server draft whose latest save is still queued', () => {
    expect(
      sendRefusalAfterSave({ ...ready, identity: { ...server, queued: true } })
    ).toBe('draft-not-confirmed');
  });

  it('refuses a queued handle, and an unqueued one unless the surface allows it', () => {
    expect(sendRefusalAfterSave({ ...ready, identity: handle })).toBe(
      'draft-not-confirmed'
    );
    expect(
      sendRefusalAfterSave({
        ...ready,
        identity: handle,
        unqueuedHandleMaySend: true,
      })
    ).toBeUndefined();
    expect(
      sendRefusalAfterSave({
        ...ready,
        identity: { ...handle, queued: true },
        unqueuedHandleMaySend: true,
      })
    ).toBe('draft-not-confirmed');
  });

  it('refuses when a local attachment never received a record', () => {
    expect(
      sendRefusalAfterSave({ ...ready, attachments: [uploaded, pending] })
    ).toBe('attachment-not-uploaded');
  });

  it('checks identity before attachments', () => {
    expect(
      sendRefusalAfterSave({
        ...ready,
        identity: { ...server, queued: true },
        attachments: [pending],
      })
    ).toBe('draft-not-confirmed');
  });
});

describe('refuseSend', () => {
  it('shows one failure notice with the reason as subtext', () => {
    const failure = vi.fn();
    refuseSend(
      {
        feedback: {
          success: vi.fn(),
          failure,
          alert: vi.fn(),
          loading: vi.fn(),
          dismiss: vi.fn(),
        },
      },
      'attachment-not-uploaded'
    );
    expect(failure).toHaveBeenCalledWith('Failed to send email', {
      subtext: 'Attachment not uploaded',
    });
  });
});
