import type { TranslationKey } from '@app/lib/i18n';
import type { UiOperation } from '@app/observability/ui-operation';
import { catchToResult } from '@core/util/result';
import { useQueryAccount } from '@queries/auth/use-query-account';
import {
  imapMailboxSettingsQueryOptions,
  imapRefusalCode,
  useSaveImapMailboxSettingsMutation,
} from '@queries/email/imap';
import { useQuery } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import {
  afterConflictReload,
  currentDraft,
  type FolderDraft,
  folderChange,
  type SelectableRole,
  saveError,
  withIncluded,
  withRole,
} from '../core/imap-folder-settings';

/**
 * One IMAP inbox's folder settings: the saved settings from the query cache,
 * the person's unsaved role and sync choices on top of them, and saving those
 * choices at the revision they were read at. A conflicting save reloads the
 * settings and drops the choices made on the old revision.
 */
export function createImapMailboxSettings(linkId: () => string) {
  const account = useQueryAccount();
  const query = useQuery(() =>
    imapMailboxSettingsQueryOptions(account(), linkId())
  );
  const save = useSaveImapMailboxSettingsMutation();
  const [edits, setEdits] = createSignal<FolderDraft>();
  const [error, setError] = createSignal<TranslationKey>();
  // A conflict whose reload failed: saving waits for newer settings.
  const [staleRevision, setStaleRevision] = createSignal<number>();

  // Cached settings stay on screen through a failed refetch.
  const settings = () => (query.isPending ? undefined : query.data);
  // Unsaved choices apply only to the revision they were made on.
  const draft = () => {
    const saved = settings();
    return saved ? currentDraft(saved, edits()) : undefined;
  };
  const edit = (change: (draft: FolderDraft) => FolderDraft) => {
    const current = draft();
    if (current) setEdits(change(current));
  };

  return {
    settings,
    loadFailed: () => query.isError && !query.data,
    /** Whether the settings failed to load or to reload after a conflict. */
    readFailed: () =>
      (query.isError && !query.data) || error() === 'imap.readFailed',
    /** Read the settings again; a successful read lifts a failed reload's block. */
    async retry() {
      const reload = await query.refetch();
      if (!reload.isSuccess) return;
      setStaleRevision(undefined);
      setError(undefined);
    },
    retrying: () => query.isFetching,
    error: () =>
      error() ?? (query.isError && !query.data ? 'imap.readFailed' : undefined),
    saving: () => save.isPending,
    canSave: () => {
      const saved = settings();
      return !!saved && !save.isPending && saved.revision !== staleRevision();
    },
    roleOverride: (folderId: string) => draft()?.roles[folderId],
    included: (folderId: string) => !draft()?.excluded.includes(folderId),
    setRole(folderId: string, role: SelectableRole | undefined) {
      edit((current) => withRole(current, folderId, role));
    },
    setIncluded(folderId: string, included: boolean) {
      edit((current) => withIncluded(current, folderId, included));
    },
    /** Resolves true once saved; otherwise the error says why. */
    async save(operation: UiOperation): Promise<boolean> {
      const current = draft();
      if (!current || save.isPending || current.revision === staleRevision())
        return false;
      setError(undefined);
      const result = await catchToResult(() =>
        save.mutateAsync({
          linkId: linkId(),
          span: operation.span,
          change: folderChange(current),
        })
      );
      if (result.isOk()) {
        setEdits(undefined);
        return true;
      }
      const reason = saveError(imapRefusalCode(result.error));
      if (reason !== 'imap.settingsChanged') {
        setError(reason);
        return false;
      }
      const reload = await operation.span.span(
        'email.imap.settings.reload',
        () => query.refetch()
      );
      const outcome = afterConflictReload(reload.isSuccess, current.revision);
      setStaleRevision(outcome.staleRevision);
      setError(outcome.error);
      return false;
    },
  };
}
