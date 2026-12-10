import {
  buildFolderTree,
  filterBackingFolders,
} from '@app/features/drive-view/core/folder-tree';
import type { DriveFolderNode } from '@app/features/drive-view/core/types';
import type { EntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { ancestorIds } from '@app/util/tree';
import { createFreshSearch, NAME_MATCH_RANKING } from '@core/util/freshSort';
import type { FolderRow } from '@queries/storage/folder-list';
import { match } from 'ts-pattern';
import type { EntityData } from '../types/entity';

/** My Drive's key in the picker. Folder ids are UUIDs, so it never collides. */
export const ROOT_KEY = 'my-drive';

/**
 * The item's folder (false: My Drive), or undefined when its data doesn't
 * say: Quick Access entries and forms carry no folder field, and reading them
 * as My Drive would refuse to move a nested file there.
 */
function knownLocation(entity: EntityData): string | false | undefined {
  return 'projectId' in entity ? (entity.projectId ?? false) : undefined;
}

export type FolderSection = 'mine' | 'shared';

/**
 * Whether the items can go here: `current` holds every item already, `moving`
 * is a moved folder and `inside-moving` sits under one (a folder can't go
 * inside itself).
 */
export type DestinationState =
  | 'available'
  | 'current'
  | 'moving'
  | 'inside-moving';

export type PickerFolder = {
  /** `ROOT_KEY` or the folder id. */
  key: string;
  /** Null for My Drive. */
  id: string | null;
  name: string;
  section: FolderSection;
  state: DestinationState;
  /** The rows above this one, outermost first, section name included. */
  path: readonly string[];
  parentKey: string | undefined;
  children: readonly PickerFolder[];
  /** Set when the folder backs a native project, shown with its icon. */
  initiativeId?: string | null;
  appearance?: EntityAppearance | null;
};

export type FolderPicker = {
  /** My Drive, holding the folders the user owns. */
  root: PickerFolder;
  /** Top-level folders others share with the user. */
  shared: readonly PickerFolder[];
  byKey: ReadonlyMap<string, PickerFolder>;
};

/** Which rows are expanded and which one is chosen. */
export type FolderPickerView = {
  expanded: readonly string[];
  /** None while the items' folder loads, or once the chosen one is gone. */
  active: string | undefined;
};

export type FolderTreeKey =
  | 'ArrowDown'
  | 'ArrowUp'
  | 'ArrowRight'
  | 'ArrowLeft'
  | 'Home'
  | 'End';

export type FolderSearchRow =
  | { kind: 'folder'; folder: PickerFolder }
  | { kind: 'create'; name: string };

/** A folder followed by its parents, tolerating missing or looping parents. */
function folderAncestry(
  folders: ReadonlyMap<string, FolderRow>,
  folderId: string
): FolderRow[] {
  if (!folders.has(folderId)) return [];
  const parentIds = ancestorIds(folderId, (id) => {
    const parentId = folders.get(id)?.parentId;
    return parentId && folders.has(parentId) ? parentId : undefined;
  });
  return [folderId, ...parentIds].map((id) => folders.get(id)!);
}

export const indexFolders = (
  folders: readonly FolderRow[]
): ReadonlyMap<string, FolderRow> =>
  new Map(folders.map((folder) => [folder.id, folder]));

/**
 * The entities a move into the folder (null: Drive's root) would change.
 * Empty when there is nothing to do, or when a folder would land inside itself.
 */
export function entitiesToMove<TEntity extends EntityData>(
  entities: readonly TEntity[],
  folderId: string | null,
  folders: ReadonlyMap<string, FolderRow>
): TEntity[] {
  if (folderId === null) {
    return entities.filter((entity) => knownLocation(entity) !== false);
  }
  const ancestors = new Set(
    folderAncestry(folders, folderId).map((folder) => folder.id)
  ).add(folderId);
  if (entities.some((e) => e.type === 'project' && ancestors.has(e.id))) {
    return [];
  }
  return entities.filter((entity) => knownLocation(entity) !== folderId);
}

function destinationState(
  entities: readonly EntityData[],
  folderId: string | null,
  folders: ReadonlyMap<string, FolderRow>,
  moved: ReadonlySet<string>
): DestinationState {
  if (folderId !== null) {
    if (moved.has(folderId)) return 'moving';
    const parents = folderAncestry(folders, folderId).slice(1);
    if (parents.some((parent) => moved.has(parent.id))) return 'inside-moving';
  }
  return entitiesToMove(entities, folderId, folders).length
    ? 'available'
    : 'current';
}

/**
 * The picker's folder tree, shaped like Drive's sidebar: My Drive with the
 * folders the user owns, then the folders shared with them. A folder whose
 * parent is out of reach, hidden, or in the other section, is a top-level row.
 */
export function folderPicker(options: {
  folders: readonly FolderRow[];
  userId: string | undefined;
  entities: readonly EntityData[];
  rootName: string;
  sharedName: string;
  /**
   * Leaves out folders that back a project, as Drive does without
   * `enable-project-folders`. They still count as parents, so a folder under
   * a moved one stays marked.
   */
  hideProjectFolders?: boolean;
}): FolderPicker {
  const { userId, entities } = options;
  const index = indexFolders(options.folders);
  const folders = filterBackingFolders(
    options.folders,
    !options.hideProjectFolders
  );
  const moved = new Set(
    entities.flatMap((entity) => (entity.type === 'project' ? [entity.id] : []))
  );
  const byKey = new Map<string, PickerFolder>();

  const toPicker = (
    node: DriveFolderNode,
    section: FolderSection,
    parent: PickerFolder | undefined,
    sectionPath: readonly string[]
  ): PickerFolder => {
    const children: PickerFolder[] = [];
    const folder: PickerFolder = {
      key: node.id,
      id: node.id,
      name: node.name,
      section,
      state: destinationState(entities, node.id, index, moved),
      path: parent ? [...parent.path, parent.name] : sectionPath,
      parentKey: parent?.key,
      children,
      ...(node.initiativeId ? { initiativeId: node.initiativeId } : {}),
      ...(node.appearance !== undefined ? { appearance: node.appearance } : {}),
    };
    byKey.set(folder.key, folder);
    for (const child of node.children)
      children.push(toPicker(child, section, folder, sectionPath));
    return folder;
  };

  const owned = folders.filter((f) => !userId || f.userId === userId);
  const others = folders.filter((f) => userId && f.userId !== userId);
  const rootChildren: PickerFolder[] = [];
  const root: PickerFolder = {
    key: ROOT_KEY,
    id: null,
    name: options.rootName,
    section: 'mine',
    state: destinationState(entities, null, index, moved),
    path: [],
    parentKey: undefined,
    children: rootChildren,
  };
  byKey.set(ROOT_KEY, root);
  for (const node of buildFolderTree(owned))
    rootChildren.push(toPicker(node, 'mine', root, []));
  const shared = buildFolderTree(others).map((node) =>
    toPicker(node, 'shared', undefined, [options.sharedName])
  );
  return { root, shared, byKey };
}

/** The rows on screen, top to bottom. */
export function visibleFolders(
  picker: FolderPicker,
  expanded: readonly string[]
): PickerFolder[] {
  const open = new Set(expanded);
  const rows: PickerFolder[] = [];
  const walk = (folder: PickerFolder) => {
    rows.push(folder);
    if (open.has(folder.key)) folder.children.forEach(walk);
  };
  walk(picker.root);
  picker.shared.forEach(walk);
  return rows;
}

function ancestorKeys(picker: FolderPicker, key: string): string[] {
  const keys: string[] = [];
  let parentKey = picker.byKey.get(key)?.parentKey;
  while (parentKey && !keys.includes(parentKey)) {
    keys.push(parentKey);
    parentKey = picker.byKey.get(parentKey)?.parentKey;
  }
  return keys;
}

/** Where the items are now, when they are all in one place. */
function currentLocationKey(
  picker: FolderPicker,
  entities: readonly EntityData[]
): string | undefined {
  const locations = new Set(entities.map(knownLocation));
  if (locations.size !== 1) return undefined;
  const [location] = locations;
  if (location === false) return ROOT_KEY;
  return location !== undefined && picker.byKey.has(location)
    ? location
    : undefined;
}

/**
 * The picker opens on the items' folder, with it and the folders open in a
 * split revealed. Items known to be in several places start on My Drive;
 * items whose one folder isn't listed (yet), or any of whose folders isn't
 * known, start on no row, so Enter can't move them before the user says where.
 */
export function initialFolderView(
  picker: FolderPicker,
  options: {
    entities: readonly EntityData[];
    openFolderIds: readonly string[];
  }
): FolderPickerView {
  const current = currentLocationKey(picker, options.entities);
  const revealed = [
    ...(current ? [current] : []),
    ...options.openFolderIds.filter((id) => picker.byKey.has(id)),
  ];
  return {
    expanded: [
      ...new Set([
        ROOT_KEY,
        ...revealed.flatMap((key) => ancestorKeys(picker, key)),
      ]),
    ],
    active: current ?? (spreadOut(options.entities) ? ROOT_KEY : undefined),
  };
}

/** Items known to be in more than one place, none of them unknown. */
function spreadOut(entities: readonly EntityData[]): boolean {
  const locations = new Set(entities.map(knownLocation));
  return locations.size > 1 && !locations.has(undefined);
}

/** Whether a row is on screen: every row above it is open. */
export function rowShown(
  picker: FolderPicker,
  expanded: readonly string[],
  key: string
): boolean {
  return (
    picker.byKey.has(key) &&
    ancestorKeys(picker, key).every((row) => expanded.includes(row))
  );
}

/** Expands every row above `key` and chooses it. */
export function revealFolder(
  picker: FolderPicker,
  view: FolderPickerView,
  key: string
): FolderPickerView {
  if (!picker.byKey.has(key)) return view;
  return {
    expanded: [...new Set([...view.expanded, ...ancestorKeys(picker, key)])],
    active: key,
  };
}

/**
 * Keeps a view valid as the folder list changes: the chosen row stays chosen,
 * with the rows above it expanded. Once it is gone nothing is chosen, so the
 * items never go somewhere the user didn't pick. Returns `view` itself when
 * nothing needs to change.
 */
export function reconcileFolderView(
  picker: FolderPicker,
  view: FolderPickerView
): FolderPickerView {
  if (view.active === undefined) return view;
  if (!picker.byKey.has(view.active)) return { ...view, active: undefined };
  const hidden = ancestorKeys(picker, view.active).some(
    (key) => !view.expanded.includes(key)
  );
  return hidden ? revealFolder(picker, view, view.active) : view;
}

/** Opens or closes a row; closing one around the chosen row chooses it. */
export function toggleFolder(
  picker: FolderPicker,
  view: FolderPickerView,
  key: string
): FolderPickerView {
  if (!view.expanded.includes(key))
    return { ...view, expanded: [...view.expanded, key] };
  const expanded = view.expanded.filter((open) => open !== key);
  const active =
    view.active !== undefined && ancestorKeys(picker, view.active).includes(key)
      ? key
      : view.active;
  return { expanded, active };
}

/**
 * The WAI-ARIA tree keys: move, open, close, step in and out. With no row
 * chosen, a key chooses the first row (the last for ↑ and End). Returns
 * `view` itself when the key changes nothing.
 */
export function folderTreeKeyStep(
  picker: FolderPicker,
  view: FolderPickerView,
  key: FolderTreeKey
): FolderPickerView {
  const rows = visibleFolders(picker, view.expanded);
  const choose = (next: PickerFolder | undefined): FolderPickerView =>
    next && next.key !== view.active ? { ...view, active: next.key } : view;
  const index = rows.findIndex((row) => row.key === view.active);
  if (index < 0)
    return choose(key === 'ArrowUp' || key === 'End' ? rows.at(-1) : rows[0]);
  const row = rows[index];
  if (!row) return view;
  const isOpen = view.expanded.includes(row.key) && row.children.length > 0;

  return match(key)
    .with('ArrowDown', () => choose(rows[index + 1]))
    .with('ArrowUp', () => choose(rows[index - 1]))
    .with('Home', () => choose(rows[0]))
    .with('End', () => choose(rows.at(-1)))
    .with('ArrowRight', () => {
      if (!row.children.length) return view;
      if (isOpen) return choose(row.children[0]);
      return toggleFolder(picker, view, row.key);
    })
    .with('ArrowLeft', () => {
      if (isOpen) return toggleFolder(picker, view, row.key);
      return choose(
        row.parentKey ? picker.byKey.get(row.parentKey) : undefined
      );
    })
    .exhaustive();
}

/**
 * Where New folder puts a folder: inside the chosen one when the user owns it
 * and it isn't being moved or inside a folder that is, else in My Drive. The
 * items' current folder can hold the new one.
 */
export function newFolderParentKey(
  picker: FolderPicker,
  activeKey: string | undefined
): string {
  const folder =
    activeKey === undefined ? undefined : picker.byKey.get(activeKey);
  if (
    !folder ||
    folder.section !== 'mine' ||
    folder.state === 'moving' ||
    folder.state === 'inside-moving'
  )
    return ROOT_KEY;
  return folder.key;
}

type SearchCandidate = { folder: PickerFolder; boost: number };

// Boosts order rows within a name-match group; they never lift a row past a
// better name match.
const searchCandidates = createFreshSearch<SearchCandidate>({
  config: {
    ...NAME_MATCH_RANKING,
    timeWeight: 0,
    boostFn: (candidate) => candidate.boost,
  },
  getName: (candidate) => candidate.folder.name,
  getTimestamp: () => ({}),
});

/**
 * The flat list typing switches to: every folder whose name matches, with its
 * path, then a row that creates a folder with that name unless one has it.
 */
export function searchFolderRows(
  picker: FolderPicker,
  query: string,
  openFolderIds: readonly string[]
): FolderSearchRow[] {
  const name = query.trim();
  if (!name) return [];
  const candidates = [...picker.byKey.values()].map(
    (folder): SearchCandidate => {
      if (folder.id && openFolderIds.includes(folder.id))
        return { folder, boost: 0.5 };
      return { folder, boost: folder.section === 'mine' ? 0.2 : 0 };
    }
  );
  // Already ordered by name match, then score.
  const matches = searchCandidates(candidates, name).map(
    ({ item }): FolderSearchRow => ({ kind: 'folder', folder: item.folder })
  );
  const lower = name.toLocaleLowerCase();
  const exists = [...picker.byKey.values()].some(
    (folder) => folder.id && folder.name.toLocaleLowerCase() === lower
  );
  return exists ? matches : [...matches, { kind: 'create', name }];
}

/** Whether a result can take the items: a create row always can. */
export const canTakeItems = (row: FolderSearchRow | undefined) =>
  row?.kind === 'create' || row?.folder.state === 'available';

/** A result's identity across folder list refreshes. */
export const searchRowKey = (row: FolderSearchRow) =>
  row.kind === 'folder' ? row.folder.key : `create:${row.name}`;

/**
 * The result typing starts on: the first that can take the items, else the
 * first row.
 */
export function firstSearchKey(
  rows: readonly FolderSearchRow[]
): string | undefined {
  const row = rows[Math.max(rows.findIndex(canTakeItems), 0)];
  return row && searchRowKey(row);
}

/**
 * The chosen result's index as the results refresh, or -1 once it is gone:
 * the choice never moves to a folder the user didn't pick.
 */
export const activeSearchIndex = (
  rows: readonly FolderSearchRow[],
  key: string | undefined
): number =>
  key === undefined ? -1 : rows.findIndex((row) => searchRowKey(row) === key);
