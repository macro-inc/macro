import type { TranslationKey } from '@app/lib/i18n';
import type {
  AccountMailSettings,
  FolderRole,
  FolderSetting,
  ImapMailboxSettings,
  UpdateImapMailboxSettings,
} from '@service-email/generated/schemas';
import { ImapConnectionErrorCode } from '@service-email/generated/schemas/imapConnectionErrorCode';

/** Roles a person can assign; Inbox stays the server's inbox. */
export const SELECTABLE_ROLES = [
  'sent',
  'drafts',
  'archive',
  'trash',
  'junk',
  'other',
] as const satisfies readonly FolderRole[];

export type SelectableRole = (typeof SELECTABLE_ROLES)[number];

/** Unsaved role and sync choices, tied to the revision they were made on. */
export type FolderDraft = {
  revision: number;
  roles: Record<string, SelectableRole>;
  excluded: string[];
};

export function draftFrom(settings: AccountMailSettings): FolderDraft {
  return {
    revision: settings.revision,
    roles: Object.fromEntries(
      settings.folders.flatMap((folder) => {
        const role = SELECTABLE_ROLES.find(
          (option) => option === folder.roleOverride
        );
        return role ? [[folder.id, role]] : [];
      })
    ),
    excluded: settings.folders
      .filter((folder) => folder.excluded)
      .map((folder) => folder.id),
  };
}

/** Choices made on an older revision give way to the saved settings. */
export function currentDraft(
  saved: AccountMailSettings,
  edits: FolderDraft | undefined
): FolderDraft {
  return edits?.revision === saved.revision ? edits : draftFrom(saved);
}

export function withRole(
  draft: FolderDraft,
  folderId: string,
  role: SelectableRole | undefined
): FolderDraft {
  const roles = { ...draft.roles };
  if (role) roles[folderId] = role;
  else delete roles[folderId];
  return { ...draft, roles };
}

export function withIncluded(
  draft: FolderDraft,
  folderId: string,
  included: boolean
): FolderDraft {
  const excluded = draft.excluded.filter((id) => id !== folderId);
  return {
    ...draft,
    excluded: included ? excluded : [...excluded, folderId],
  };
}

export function folderChange(draft: FolderDraft): UpdateImapMailboxSettings {
  return {
    expectedRevision: draft.revision,
    roleOverrides: draft.roles,
    excludedFolderIds: draft.excluded,
  };
}

/** Whether the draft differs from the saved folder routing. */
export function foldersChanged(
  saved: AccountMailSettings,
  draft: FolderDraft
): boolean {
  const before = draftFrom(saved);
  const sameRoles =
    Object.keys(before.roles).length === Object.keys(draft.roles).length &&
    Object.entries(draft.roles).every(
      ([folderId, role]) => before.roles[folderId] === role
    );
  const sameExcluded =
    before.excluded.length === draft.excluded.length &&
    draft.excluded.every((folderId) => before.excluded.includes(folderId));
  return draft.revision !== saved.revision || !sameRoles || !sameExcluded;
}

/** The longest sender name the server accepts, in characters. */
export const MAX_SENDER_NAME_LENGTH = 100;

/** Trimmed; blank is no name. */
export function normalizeSenderName(name: string): string | undefined {
  return name.trim() || undefined;
}

/** How the From header reads with this name: `Name <address>`, or the bare address. */
export function senderPreview(name: string, address: string): string {
  const normalized = normalizeSenderName(name);
  return normalized ? `${normalized} <${address}>` : address;
}

/**
 * The partial save for the person's edits: folder routing only when it
 * changed, the name only when it changed (`null` clears it). With no edits it
 * saves the folders as they are, as the dialog always has.
 */
export function settingsChange(
  saved: ImapMailboxSettings,
  folders: FolderDraft,
  editedName: string | undefined
): UpdateImapMailboxSettings {
  const savedName = saved.displayName ?? undefined;
  const name =
    editedName === undefined ? savedName : normalizeSenderName(editedName);
  const nameChanged = name !== savedName;
  if (!nameChanged) return folderChange(folders);
  const displayName = { displayName: name ?? null };
  return foldersChanged(saved, folders)
    ? { ...folderChange(folders), ...displayName }
    : displayName;
}

/** A conflict means the settings changed since they were read. */
export function saveError(code?: ImapConnectionErrorCode): TranslationKey {
  if (
    code === ImapConnectionErrorCode.conflict ||
    code === ImapConnectionErrorCode.connection_changed
  )
    return 'imap.settingsChanged';
  if (code === ImapConnectionErrorCode.invalid) return 'imap.invalidFolders';
  return 'imap.saveFailed';
}

/**
 * After a conflicting save the settings reload. Until a reload succeeds the
 * old revision stays unsaveable, so the same stale save can't be sent again.
 */
export function afterConflictReload(
  reloaded: boolean,
  revision: number
): { error: TranslationKey; staleRevision?: number } {
  if (reloaded) return { error: 'imap.settingsChanged' };
  return { error: 'imap.readFailed', staleRevision: revision };
}

/** Server Drafts are never synced, so they never count as left out of a sync. */
export function outsideSync(folder: FolderSetting): boolean {
  return (
    folder.monitored === false &&
    !folder.excluded &&
    folder.effectiveRole !== 'drafts'
  );
}
