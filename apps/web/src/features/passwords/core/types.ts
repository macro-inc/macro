import { PASSWORD_KINDS } from './kinds';
import { nameLikeness, RESEMBLANCE } from './name-likeness';

export type PasswordKind =
  | 'login'
  | 'card'
  | 'note'
  | 'identity'
  | 'api'
  | 'verification_code';
export type PasswordItem = {
  id: string;
  teamId: string;
  name: string;
  kind: PasswordKind;
  url: string | null;
  folderId: string | null;
  favorite: boolean;
  version: number;
  hasTotp: boolean;
  shared: boolean;
  shareCount: number;
  /** The whole team can use it; false for an item kept to its creator. */
  sharedWithTeam: boolean;
  /** The viewer may share, move or delete it (its creator or a team admin). */
  canManage: boolean;
  /**
   * The viewer may change it: its name, values and verification code. Granted
   * separately from `canManage`, so a view-only grantee can reveal but not edit.
   */
  canEdit: boolean;
  /** Where agents may send the value, pinned by an agent; null until pinned. */
  credentialUse: PasswordCredentialUse | null;
  /** A card's network, read by the server from its current number; null otherwise. */
  cardBrand: PasswordCardBrand | null;
  createdAt: string;
  updatedAt: string;
  lastUsedAt: string | null;
};
/**
 * A card's network. Mapped from the vault's `PasswordCardBrand` in the source,
 * which fails to compile if the server names one this list lacks.
 */
export type PasswordCardBrand =
  | 'visa'
  | 'mastercard'
  | 'american_express'
  | 'discover'
  | 'diners_club'
  | 'jcb'
  | 'union_pay'
  | 'maestro'
  | 'mir'
  | 'other';
/**
 * Hosts an agent may send the item's value to, and how it is sent. Mapped from
 * the vault's `PasswordCredentialUse` in the source, which fails to compile if
 * the two drift.
 */
export type PasswordCredentialUse = {
  hosts: string[];
  scheme: 'bearer' | { header: string };
};
export type PasswordValues = {
  username: string;
  password: string;
  notes: string;
  fields: { label: string; value: string }[];
  /** A card's expiry; never sent for another kind. */
  cardExpiry?: PasswordCardExpiry | null;
};
/** The last month a card can be used; `month` is 1 for January. */
export type PasswordCardExpiry = { year: number; month: number };
export type PasswordFolder = {
  id: string;
  name: string;
  parentId: string | null;
};
export type PasswordGrant = {
  kind: 'user' | 'team';
  id: string;
  permission: 'view' | 'edit';
};
export type PasswordActivity = {
  id: string;
  action:
    | 'create'
    | 'update'
    | 'delete'
    | 'reveal'
    | 'copy'
    | 'share'
    | 'totp_setup'
    | 'totp_remove'
    | 'totp_code';
  occurredAt: string;
};
export type PasswordVersion = { version: number; createdAt: string };
export type PasswordDraft = {
  name: string;
  kind: PasswordKind;
  url: string;
  folderId: string | null;
  favorite: boolean;
  /** Only for new items: kept to its creator instead of shared with the team. */
  private: boolean;
  values: PasswordValues;
};
export type PasswordFilter =
  | 'all'
  | 'favorites'
  | 'recent'
  | 'shared'
  | `folder:${string}`;

/**
 * Items in a collection. A folder includes its subfolders' items; an item whose
 * folder no longer exists is treated as unfiled.
 */
export function filterItems(
  items: PasswordItem[],
  filter: PasswordFilter,
  search: string,
  folders: readonly PasswordFolder[] = [],
  kinds: readonly PasswordKind[] = []
) {
  const scope = filter.startsWith('folder:')
    ? folderSubtree(folders, filter.slice(7))
    : undefined;
  const query = search.trim().toLocaleLowerCase();
  const scored = items.flatMap((item) => {
    if (filter === 'favorites' && !item.favorite) return [];
    if (filter === 'recent' && !item.lastUsedAt) return [];
    if (filter === 'shared' && !item.shared) return [];
    if (scope && !(item.folderId && scope.has(item.folderId))) return [];
    if (kinds.length > 0 && !kinds.includes(item.kind)) return [];
    const text = `${item.name} ${item.url ?? ''}`.toLocaleLowerCase();
    const contains = text.includes(query);
    // As the vault's search: a typo or a longer search still finds a name.
    const likeness = query === '' ? 0 : nameLikeness(query, text);
    if (!contains && likeness < RESEMBLANCE) return [];
    return [{ item, contains, likeness }];
  });
  if (filter === 'recent')
    scored.sort((left, right) =>
      (right.item.lastUsedAt ?? '').localeCompare(left.item.lastUsedAt ?? '')
    );
  // Those that contain the search first, in their order, then those it
  // only resembles, most alike first.
  if (query !== '')
    scored.sort(
      (left, right) =>
        Number(right.contains) - Number(left.contains) ||
        (left.contains ? 0 : right.likeness - left.likeness)
    );
  return scored.map(({ item }) => item);
}

/** How the item list is sectioned. */
export type PasswordGroupBy = 'none' | 'kind';

/** Items by type, in the New menu's order; a type with no items is left out. */
export function groupByKind(
  items: readonly PasswordItem[]
): { kind: PasswordKind; items: PasswordItem[] }[] {
  return PASSWORD_KINDS.map((kind) => ({
    kind,
    items: items.filter((item) => item.kind === kind),
  })).filter((group) => group.items.length > 0);
}

export function validateDraft(
  draft: PasswordDraft
): 'name' | 'url' | undefined {
  if (!draft.name.trim()) return 'name';
  if (draft.url) {
    try {
      const url = new URL(draft.url);
      if (url.protocol !== 'https:' && url.protocol !== 'http:') return 'url';
    } catch {
      return 'url';
    }
  }
}

export type PasswordRecipient = {
  kind: 'user' | 'team';
  id: string;
  name: string;
};

/** The folder and every folder under it; cycles from stale data stop the walk. */
export function folderSubtree(
  folders: readonly PasswordFolder[],
  id: string
): Set<string> {
  const result = new Set([id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const folder of folders)
      if (
        folder.parentId &&
        result.has(folder.parentId) &&
        !result.has(folder.id)
      ) {
        result.add(folder.id);
        grew = true;
      }
  }
  return result;
}

/** Folder names from the top level down to `id`. */
export function folderPath(
  folders: readonly PasswordFolder[],
  id: string | null
): string[] {
  const byId = new Map(folders.map((folder) => [folder.id, folder]));
  const path: string[] = [];
  const seen = new Set<string>();
  let current = id ? byId.get(id) : undefined;
  while (current && !seen.has(current.id)) {
    seen.add(current.id);
    path.unshift(current.name);
    current = current.parentId ? byId.get(current.parentId) : undefined;
  }
  return path;
}

/** A reviewer's answer to an agent's access request. */
export type AgentRequestDecision = 'view' | 'edit' | 'deny';
