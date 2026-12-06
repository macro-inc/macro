import { t } from '@app/lib/i18n';
import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import type * as Layer from 'effect/Layer';
import { createSignal } from 'solid-js';
import {
  CurrentDriveSpan,
  DriveFolderCreation,
  type DriveTelemetry,
} from '../context/drive-services';
import type {
  FolderDraft,
  FolderOutcome,
  FolderSubmission,
  FolderUpload,
} from '../core/folder-composer';
import { driveInteraction } from './drive-host-programs';

/**
 * Creates the draft's folder (or reuses the one an earlier attempt made),
 * saves its tags, then uploads every file at once. A failed step hands the
 * draft back holding only what is left to do. Reads nothing from the
 * composer, so it finishes after the composer is gone.
 */
export const finishFolder = (draft: FolderDraft) =>
  Effect.gen(function* () {
    const creation = yield* DriveFolderCreation;
    const id = draft.createdId ?? (yield* creation.create(draft.name));
    const tags = yield* Effect.exit(creation.saveTags(id, draft.tags));
    const uploads = yield* Effect.forEach(
      draft.files,
      (file) => Effect.exit(creation.upload(id, file)),
      { concurrency: 'unbounded' }
    );
    const failedFiles = draft.files.filter((_, index) =>
      Exit.isFailure(uploads[index])
    );
    const span = yield* CurrentDriveSpan;
    span?.setAttr('drive.folder.tags_failed', Exit.isFailure(tags) ? 1 : 0);
    span?.setAttr('drive.folder.failed_files', failedFiles.length);
    if (Exit.isFailure(tags) || failedFiles.length) {
      return {
        type: 'failed',
        draft: {
          ...draft,
          createdId: id,
          files: failedFiles,
          error: t('entityActions.toastFolderItemsSaveFailed'),
        },
      } satisfies FolderOutcome;
    }
    return { type: 'created', id, name: draft.name } satisfies FolderOutcome;
  }).pipe(
    driveInteraction('drive.folder_compose', {
      'drive.files': draft.files.length,
      'drive.folder.retry': draft.createdId ? 1 : 0,
    }),
    Effect.catchTag('DriveWriteError', () =>
      Effect.succeed<FolderOutcome>({
        type: 'failed',
        draft: { ...draft, error: t('entityActions.toastFolderCreateError') },
      })
    )
  );

export function createFolderComposer(
  services: Layer.Layer<DriveFolderCreation | DriveTelemetry>,
  initial?: FolderDraft
) {
  const [name, setName] = createSignal(initial?.name ?? '');
  const [tags, setTags] = createSignal(initial?.tags ?? {});
  const [files, setFiles] = createSignal<FolderUpload[]>(initial?.files ?? []);
  const createdId = () => initial?.createdId;
  const [pending, setPending] = createSignal(false);
  const [error, setError] = createSignal(initial?.error);
  const snapshot = (): FolderDraft => ({
    name: name(),
    tags: Object.fromEntries(
      Object.entries(tags()).map(([id, ids]) => [id, [...ids]])
    ),
    files: [...files()],
    createdId: createdId(),
    error: error(),
  });

  const submit = (): FolderSubmission | undefined => {
    if (pending() || !name().trim()) return;
    setPending(true);
    const draft = { ...snapshot(), name: name().trim(), error: undefined };
    // A root fiber, not one this composer owns: the host keeps the
    // submission after it dismisses the composer.
    return {
      result: Effect.runPromise(
        finishFolder(draft).pipe(Effect.provide(services))
      ),
    };
  };

  return {
    name,
    setName,
    tags,
    setTags,
    files,
    createdId,
    pending,
    error,
    snapshot,
    submit,
    addFiles: (entries: FolderUpload[]) => {
      setFiles((current) => [...current, ...entries]);
    },
    removeFile: (entry: FolderUpload) =>
      setFiles((current) => current.filter((file) => file !== entry)),
    clear() {
      if (pending() || createdId()) return;
      setName('');
      setTags({});
      setFiles([]);
      setError(undefined);
    },
  };
}
