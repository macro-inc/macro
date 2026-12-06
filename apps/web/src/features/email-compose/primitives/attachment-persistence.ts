import { startUiOperation } from '@app/observability/ui-operation';
import { fireAndForget } from '@core/util/fireAndForget';
import { Mutex } from 'async-mutex';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type {
  EmailAttachmentStorage,
  EmailComposeFeedback,
  EmailConnectivity,
  EmailDraftStorage,
} from '../context/compose-capabilities';
import {
  draftFormAttachments,
  forwardedAttachmentIntentKey,
} from '../core/draft-form-attachments';
import type { DraftFormAttachment } from './email-form-state';
import type { EmailFormContextValue } from './email-form-types';

type AttachmentState = Pick<
  EmailFormContextValue['attachments'],
  | 'list'
  | 'replace'
  | 'markUploadComplete'
  | 'markForwardedRegistered'
  | 'assignAttachmentId'
  | 'markAttachmentUploaded'
  | 'clearAttachmentId'
  | 'removeByFile'
  | 'removeById'
  | 'removeForwarded'
>;

const localForwardedChanges = new Map<string, Mutex>();

async function withForwardedChanges<T>(
  draftId: string,
  draftGeneration: number,
  change: () => Promise<T>
): Promise<T> {
  const name = `macro-email-forwarded:${draftId}:${draftGeneration}`;
  if (navigator.locks) return await navigator.locks.request(name, change);
  const lock = localForwardedChanges.get(name) ?? new Mutex();
  localForwardedChanges.set(name, lock);
  try {
    return await lock.runExclusive(change);
  } finally {
    if (!lock.isLocked()) localForwardedChanges.delete(name);
  }
}

/**
 * Attachment creation requires connectivity; existing files remain in the
 * durable working copy while offline. Resolves true when the add must not proceed.
 */
export async function refuseAttachmentsOffline(
  connectivity: EmailConnectivity,
  notices: Pick<EmailComposeFeedback, 'blockingNotice'>
): Promise<boolean> {
  if (!connectivity.looksOffline()) return false;
  await notices.blockingNotice({
    title: "You're offline",
    body: "Attachments can't be added while you're offline. Reconnect and try again.",
  });
  return true;
}

/** Attachment transport and completion, independent of draft/send orchestration. */
export function createAttachmentPersistence(options: {
  attachments: AttachmentState;
  /** Durable working copies must not hide attachments still present on the server. */
  confirmRemoval?: boolean;
  allowed?: Accessor<boolean>;
  draftId: Accessor<string | null | undefined>;
  threadId?: Accessor<string | null | undefined>;
  inboxId: Accessor<string | undefined>;
  draftGeneration?: Accessor<number>;
  reloadDraft?: EmailDraftStorage['reloadDraft'];
  services: Pick<
    EmailAttachmentStorage,
    | 'completeAttachment'
    | 'uploadAttachments'
    | 'addForwardedAttachments'
    | 'readRemovedForwardedAttachments'
    | 'removeAttachment'
    | 'removeForwardedAttachment'
  >;
}) {
  // An assigned ID only proves that the attachment record exists. Every save
  // must also wait for content uploads started by earlier concurrent saves.
  const inFlight = new Set<Promise<void>>();
  const pendingFiles = new Map<File, number>();
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    generation += 1;
  });
  const [uploading, setUploading] = createSignal(false);
  let generation = 0;
  const [removals, setRemovals] = createSignal(0);
  const [registering, setRegistering] = createSignal(0);
  // Registration and removal write the same draft associations. Each
  // operation must see the form left by the preceding one.
  const forwardingUnverified = () =>
    options.attachments
      .list()
      .some((file) => file.type === 'forwarded' && file.registrationUnverified);
  const registerForwarded = async (
    draft: Omit<
      Parameters<EmailAttachmentStorage['addForwardedAttachments']>[0],
      'attachments' | 'onRegistered'
    >,
    stillCurrent: () => boolean
  ) => {
    if (
      !options.attachments
        .list()
        .some((item) => item.type === 'forwarded' && item.registrationPending)
    )
      return;
    setRegistering((count) => count + 1);
    try {
      await withForwardedChanges(
        draft.draftId,
        draft.draftGeneration ?? 0,
        async () => {
          if (!stillCurrent()) return;
          const removed =
            await options.services.readRemovedForwardedAttachments?.(
              draft.draftId,
              draft.draftGeneration ?? 0
            );
          if (!stillCurrent()) return;
          if (removed?.size) {
            // A prior DELETE might have failed after its intent was stored.
            // Verify those files before delivery instead of replaying the POST.
            options.attachments.replace(
              options.attachments
                .list()
                .map((file) =>
                  file.type === 'forwarded' &&
                  file.registrationPending &&
                  removed.has(forwardedAttachmentIntentKey(file))
                    ? {
                        ...file,
                        registrationPending: false,
                        registrationUnverified: true,
                      }
                    : file
                )
            );
          }
          const attachments = options.attachments
            .list()
            .filter((item) => item.type === 'forwarded')
            .filter((item) => item.attachmentId && item.registrationPending)
            .map(({ attachmentId, registrationIntent }) => ({
              attachmentId,
              registrationIntent,
            }));
          if (!attachments.length) return;
          await options.services.addForwardedAttachments({
            ...draft,
            attachments,
            onRegistered: (attachmentId) => {
              const registered = attachments.find(
                (file) => file.attachmentId === attachmentId
              );
              if (registered && stillCurrent())
                options.attachments.markForwardedRegistered(
                  new Set([forwardedAttachmentIntentKey(registered)])
                );
            },
          });
          if (!stillCurrent()) return;
          options.attachments.markForwardedRegistered(
            new Set(attachments.map(forwardedAttachmentIntentKey))
          );
        }
      );
    } finally {
      setRegistering((count) => count - 1);
    }
  };

  return {
    uploading: () => uploading() || registering() > 0 || removals() > 0,
    forwardingPending: () =>
      options.attachments
        .list()
        .some((item) => item.type === 'forwarded' && item.registrationPending),
    forwardingUnverified,
    async verifyForwarded() {
      const draftId = options.draftId();
      const threadId = options.threadId?.();
      const draftGeneration = options.draftGeneration?.() ?? 0;
      const version = generation;
      const reloadDraft = options.reloadDraft;
      if (
        !draftId ||
        !threadId ||
        !reloadDraft ||
        options.allowed?.() === false
      )
        return 'unavailable';
      const operation = startUiOperation('email.send.verify_attachments');

      return withForwardedChanges(draftId, draftGeneration, async () => {
        const draft = await operation.run(() => reloadDraft(draftId, threadId));
        if (
          !draft ||
          !draft.is_draft ||
          (draft.draft_generation ?? 0) !== draftGeneration ||
          disposed ||
          version !== generation ||
          options.draftId() !== draftId ||
          (options.draftGeneration?.() ?? 0) !== draftGeneration ||
          options.allowed?.() === false
        )
          return 'unavailable';

        const saved = new Map(
          draftFormAttachments(draft).map((file) => [file.attachmentId, file])
        );
        const before = options.attachments.list();
        const retained = before.flatMap((file) => {
          const authoritative = saved.get(file.attachmentId);
          saved.delete(file.attachmentId);
          if (
            file.type === 'document' ||
            (file.type === 'local' && (authoritative || !file.uploaded)) ||
            (file.type === 'forwarded' &&
              file.registrationPending &&
              !authoritative)
          )
            return [file];
          if (!authoritative) return [];
          return [
            file.type === 'forwarded' && authoritative.type === 'forwarded'
              ? {
                  ...authoritative,
                  registrationIntent: file.registrationIntent,
                }
              : authoritative,
          ];
        });
        options.attachments.replace([...retained, ...saved.values()]);
        return retained.length !== before.length || saved.size
          ? 'changed'
          : 'ready';
      }).then(
        (result) => {
          operation.finish(result === 'unavailable' ? 'error' : 'success');
          return result;
        },
        (error) => {
          operation.finish('error');
          throw error;
        }
      );
    },
    removing: () => removals() > 0,
    /** Local files can be uploaded again; remote-only draft files cannot be cloned. */
    detach() {
      generation += 1;
      let removed = 0;
      for (const attachment of options.attachments.list()) {
        if (attachment.type === 'local') {
          options.attachments.clearAttachmentId(attachment.file);
        } else if (attachment.type === 'remote') {
          options.attachments.removeById(attachment.attachmentId);
          removed += 1;
        }
      }
      const attachments = options.attachments.list();
      if (attachments.some((attachment) => attachment.type === 'forwarded')) {
        options.attachments.replace(
          attachments.map((attachment) =>
            attachment.type === 'forwarded'
              ? {
                  ...attachment,
                  registrationPending: true,
                  registrationIntent: crypto.randomUUID(),
                  registrationUnverified: false,
                }
              : attachment
          )
        );
      }
      return removed;
    },
    async upload(draftId: string, inbox = { inboxId: options.inboxId() }) {
      if (disposed || options.allowed?.() === false) return;
      const uploadGeneration = generation;
      const draftGeneration = options.draftGeneration?.() ?? 0;
      const stillCurrent = () =>
        !disposed &&
        options.allowed?.() !== false &&
        uploadGeneration === generation &&
        draftGeneration === (options.draftGeneration?.() ?? 0) &&
        options.draftId() === draftId &&
        options.inboxId() === inbox.inboxId;
      for (const attachment of options.attachments.list()) {
        if (
          attachment.type !== 'local' ||
          pendingFiles.get(attachment.file) === uploadGeneration ||
          !attachment.uploadPending ||
          !attachment.attachmentId
        )
          continue;
        if (options.confirmRemoval) {
          // Durable transport checks the latest receipt under a cross-tab upload lock.
          options.attachments.clearAttachmentId(attachment.file);
          continue;
        }
        await options.services.removeAttachment({
          draftId,
          attachmentId: attachment.attachmentId,
          inboxId: inbox.inboxId,
          draftGeneration,
        });
        if (!stillCurrent()) return;
        options.attachments.clearAttachmentId(attachment.file);
      }
      const attachments = options.attachments
        .list()
        .filter(
          (
            attachment
          ): attachment is Extract<DraftFormAttachment, { type: 'local' }> =>
            attachment.type === 'local' &&
            !attachment.attachmentId &&
            pendingFiles.get(attachment.file) !== uploadGeneration
        );
      let run: Promise<void> | undefined;
      if (attachments.length) {
        for (const attachment of attachments)
          pendingFiles.set(attachment.file, uploadGeneration);
        run = options.services.uploadAttachments({
          draftId: draftId,
          attachments: attachments.map((attachment) => attachment.file),
          inboxId: inbox.inboxId,
          draftGeneration,
          onAttachmentAdded: (file, id) => {
            if (stillCurrent())
              options.attachments.assignAttachmentId(file, id);
          },
          onAttachmentUploaded: (file, id) => {
            if (stillCurrent())
              options.attachments.markAttachmentUploaded(file, id);
          },
          onAttachmentUploadFailed: (file) => {
            if (stillCurrent()) options.attachments.clearAttachmentId(file);
          },
        });
        const settled = run.then(
          () => undefined,
          () => undefined
        );
        inFlight.add(settled);
        setUploading(true);
        fireAndForget(
          settled.then(() => {
            for (const attachment of attachments)
              if (pendingFiles.get(attachment.file) === uploadGeneration)
                pendingFiles.delete(attachment.file);
            inFlight.delete(settled);
            setUploading(inFlight.size > 0);
          }),
          'email-compose'
        );
      }
      while (inFlight.size) await Promise.all([...inFlight]);
      // All work has settled; rethrow this save's own upload failure.
      if (run) await run;
      if (!stillCurrent()) return;
      for (const attachment of options.attachments.list()) {
        if (attachment.type === 'remote' && attachment.uploadPending) {
          await options.services.completeAttachment({
            draftId,
            attachmentId: attachment.attachmentId,
            inboxId: inbox.inboxId,
            draftGeneration,
          });
          if (stillCurrent())
            options.attachments.markUploadComplete(attachment.attachmentId);
        }
      }
      await registerForwarded(
        { draftId, inboxId: inbox.inboxId, draftGeneration },
        stillCurrent
      );
    },
    async remove(attachment: DraftFormAttachment) {
      const state = options.attachments;
      // Document attachments exist only in the AI draft composer, which owns
      // their removal; no draft row holds them.
      if (attachment.type === 'document') return false;
      const draftId = options.draftId();
      const removalGeneration = generation;
      const request =
        draftId && attachment.attachmentId
          ? {
              draftId,
              attachmentId: attachment.attachmentId,
              inboxId: options.inboxId(),
              draftGeneration: options.draftGeneration?.() ?? 0,
            }
          : undefined;
      const stillCurrent = () =>
        !disposed &&
        generation === removalGeneration &&
        options.draftId() === draftId &&
        options.inboxId() === request?.inboxId &&
        (options.draftGeneration?.() ?? 0) === request?.draftGeneration;
      if (attachment.type === 'forwarded') {
        const { attachmentId } = attachment;
        const intent = forwardedAttachmentIntentKey(attachment);
        const currentFile = () =>
          state
            .list()
            .find(
              (
                item
              ): item is Extract<DraftFormAttachment, { type: 'forwarded' }> =>
                item.type === 'forwarded' && item.attachmentId === attachmentId
            );
        if (!request || !options.confirmRemoval)
          state.removeForwarded(attachmentId);
        if (!request) return true;
        setRemovals((count) => count + 1);
        const removed = withForwardedChanges(
          request.draftId,
          request.draftGeneration,
          async () => {
            if (!stillCurrent()) return false;
            const current = currentFile();
            if (options.confirmRemoval && !current) return false;
            if (current && forwardedAttachmentIntentKey(current) !== intent)
              return false;
            const forwarded =
              current?.type === 'forwarded' ? current : attachment;
            try {
              await options.services.removeForwardedAttachment({
                ...request,
                ...(forwarded.registrationIntent
                  ? { registrationIntent: forwarded.registrationIntent }
                  : {}),
                allowMissing:
                  forwarded.registrationPending ||
                  forwarded.registrationUnverified,
              });
            } catch (error) {
              if (stillCurrent() && options.confirmRemoval)
                state.replace(
                  state
                    .list()
                    .map((item) =>
                      item.type === 'forwarded' &&
                      forwardedAttachmentIntentKey(item) === intent
                        ? {
                            ...item,
                            registrationPending: false,
                            registrationUnverified: true,
                          }
                        : item
                    )
                );
              throw error;
            }
            if (!stillCurrent()) return false;
            const remaining = currentFile();
            if (
              options.confirmRemoval &&
              remaining &&
              forwardedAttachmentIntentKey(remaining) === intent
            )
              state.removeForwarded(attachmentId);
            return true;
          }
        ).finally(() => setRemovals((count) => count - 1));
        if (options.confirmRemoval) return removed;
        void removed.catch(() => {});
        return true;
      }
      if (options.confirmRemoval && request) {
        setRemovals((count) => count + 1);
        try {
          await options.services.removeAttachment(request);
          if (!stillCurrent()) return false;
        } finally {
          setRemovals((count) => count - 1);
        }
      }
      if (attachment.type === 'local') state.removeByFile(attachment.file);
      else state.removeById(attachment.attachmentId);
      if (!options.confirmRemoval && request) {
        void options.services.removeAttachment(request).catch(() => {
          // Preserve the existing REST composer's optimistic removal behavior.
        });
      }
      return true;
    },
  };
}
